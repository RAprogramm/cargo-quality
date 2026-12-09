// SPDX-FileCopyrightText: 2025 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Cargo quality analysis tool for Rust code.
//!
//! This binary provides a command-line interface for analyzing and improving
//! Rust code quality according to project standards. It detects common issues
//! and suggests or applies fixes automatically.

#![allow(
    clippy::pedantic,
    clippy::nursery,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_lossless,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::missing_docs_in_private_items,
    clippy::doc_markdown,
    clippy::redundant_closure,
    clippy::wildcard_imports,
    clippy::module_name_repetitions,
    clippy::must_use_candidate,
    clippy::missing_const_for_fn,
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    clippy::use_self,
    clippy::unused_async,
    clippy::await_holding_lock,
    clippy::if_same_then_else,
    clippy::collapsible_if,
    clippy::too_many_arguments,
    clippy::needless_borrow,
    clippy::enum_glob_use,
    clippy::redundant_closure_for_method_calls,
    clippy::type_repetition_in_bounds,
    clippy::explicit_iter_loop,
    clippy::uninlined_format_args,
    clippy::let_and_return,
    clippy::manual_map,
    clippy::manual_filter,
    clippy::manual_find,
    clippy::manual_filter_map,
    clippy::filter_map_bool_then,
    clippy::map_unwrap_or,
    clippy::manual_flatten,
    clippy::map_flatten,
    clippy::unnecessary_sort_by,
    clippy::unused_enumerate_index,
    clippy::needless_pass_by_ref_mut
)]
//!
//! # Available Commands
//!
//! - `cargo qual check` - Analyze code without modifications
//! - `cargo qual fix` - Apply automatic fixes
//! - `cargo qual format` - Format code according to quality rules
//!
//! # Examples
//!
//! ```bash
//! cargo qual check src/
//! cargo qual fix --dry-run src/
//! cargo qual format .
//! ```

use std::{
    fs,
    fs::read_to_string,
    io::{self, BufWriter, Write, stdout},
    path::PathBuf,
    process::exit
};

use cargo_quality::{
    analyzer::{AnalysisResult, Fix, Issue},
    analyzers::default_analyzers,
    cli::{Command, QualityArgs, Shell},
    differ::{DiffResult, apply_diff, generate_diff, show_full, show_interactive, show_summary},
    error::{IoError, ParseError},
    file_utils::collect_rust_files,
    fixer, formatter,
    mod_rs::{ModRsResult, find_mod_rs_issues, fix_all_mod_rs},
    pure_code::{PureCodeConfig, analyze_pure_code},
    report::{GlobalReport, Report},
    splitter::{SplitConfig, dry_run, split_file, split_recursive}
};
use masterror::{AppError, AppResult};

mod help;

fn main() -> AppResult<()> {
    let args = QualityArgs::parse_args();
    match args.command {
        Command::Check {
            path,
            verbose,
            analyzer,
            color
        } => exit(check_command(&path, verbose, analyzer.as_deref(), color)?),
        Command::Fix {
            path,
            dry_run,
            analyzer
        } => fix_quality(&path, dry_run, analyzer.as_deref())?,
        Command::Format {
            path
        } => format_quality(&path)?,
        Command::Fmt {
            path: _
        } => formatter::format_code()?,
        Command::Diff {
            path,
            summary,
            interactive,
            analyzer,
            color
        } => run_diff(&path, summary, interactive, analyzer.as_deref(), color)?,
        Command::Help => {
            help::display_help();
            return Ok(());
        }
        Command::Completions {
            shell
        } => {
            generate_completions(shell);
            return Ok(());
        }
        Command::Setup => {
            setup_completions()?;
            return Ok(());
        }
        Command::ModRs {
            path,
            fix
        } => run_mod_rs(&path, fix)?,
        Command::Split {
            path,
            max_lines,
            max_impl_lines,
            strategy,
            snake_case,
            verify,
            dry_run,
            recursive,
            pure_lines,
            config
        } => run_split(
            &path,
            max_lines,
            max_impl_lines,
            &strategy,
            snake_case,
            verify,
            dry_run,
            recursive,
            pure_lines,
            config.as_deref()
        )?,
        Command::Lines {
            path,
            include_docs,
            include_tests,
            include_imports,
            include_mods,
            include_blanks,
            format
        } => run_lines(
            &path,
            include_docs,
            include_tests,
            include_imports,
            include_mods,
            include_blanks,
            &format
        )?
    }
    Ok(())
}

/// Generate shell completions.
///
/// Outputs completion script for the specified shell to stdout.
///
/// # Arguments
///
/// * `shell` - Target shell for completion generation
fn generate_completions(shell: Shell) {
    use clap::CommandFactory;
    use clap_complete::{Shell as CompShell, generate};
    let mut cmd = QualityArgs::command();
    let bin_name = "cargo-qual";
    let comp_shell = match shell {
        Shell::Bash => CompShell::Bash,
        Shell::Fish => CompShell::Fish,
        Shell::Zsh => CompShell::Zsh,
        Shell::PowerShell => CompShell::PowerShell,
        Shell::Elvish => CompShell::Elvish
    };
    generate(comp_shell, &mut cmd, bin_name, &mut stdout());
}

/// Setup shell completions automatically.
///
/// Detects current shell and installs completions to standard location.
///
/// # Returns
///
/// `AppResult<()>` - Ok if setup succeeds
fn setup_completions() -> AppResult<()> {
    let shell_name = detect_shell();
    let std_out = stdout();
    let mut out = std_out.lock();
    let Some((shell, comp_dir, file_name)) = completion_config(&shell_name) else {
        writeln!(out, "❌ Unsupported shell: {}", shell_name).map_err(IoError::from)?;
        out.write_all(
            b"Supported shells: bash, fish, zsh\n\nManual installation:\n  cargo qual completions <shell> > <completion-file>\n"
        )
        .map_err(IoError::from)?;
        return Ok(());
    };
    fs::create_dir_all(&comp_dir).map_err(IoError::from)?;
    let comp_file = comp_dir.join(file_name);
    if shell_name == "fish" {
        install_fish_completions(&comp_file)?;
    } else {
        install_generated_completions(shell, &comp_file)?;
    }
    writeln!(
        out,
        "✓ {shell_name} completions installed to: {comp_file}\n\nCompletions will be available in new {shell_name} sessions\nOr run: source {comp_file}",
        shell_name = shell_name,
        comp_file = comp_file.display()
    )
    .map_err(IoError::from)?;
    Ok(())
}

/// Detects current shell from SHELL environment variable.
///
/// # Returns
///
/// Shell name (e.g., "bash", "fish", "zsh")
#[inline]
fn detect_shell() -> String {
    use std::env;
    let shell_path = env::var("SHELL").unwrap_or_else(|_| String::from("/bin/sh"));
    let shell_path_buf = PathBuf::from(&shell_path);
    shell_path_buf
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("sh")
        .to_string()
}

/// Gets HOME directory path.
///
/// # Returns
///
/// Home directory path or "~" if not found
#[inline]
fn home_dir() -> String {
    use std::env;
    env::var("HOME").unwrap_or_else(|_| String::from("~"))
}

/// Gets XDG_CONFIG_HOME directory.
///
/// Falls back to ~/.config if not set.
///
/// # Returns
///
/// Config directory path
#[inline]
fn xdg_config_home() -> PathBuf {
    use std::env;
    env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(home_dir()).join(".config"))
}

/// Gets XDG_DATA_HOME directory.
///
/// Falls back to ~/.local/share if not set.
///
/// # Returns
///
/// Data directory path
#[inline]
fn xdg_data_home() -> PathBuf {
    use std::env;
    env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(home_dir()).join(".local").join("share"))
}

/// Gets completion configuration for a shell.
///
/// Returns None for unsupported shells.
///
/// # Arguments
///
/// * `shell_name` - Shell name (e.g., "bash", "fish", "zsh")
///
/// # Returns
///
/// Option<(Shell, PathBuf, &'static str)> - Shell type, directory, filename
fn completion_config(shell_name: &str) -> Option<(Shell, PathBuf, &'static str)> {
    match shell_name {
        "fish" => {
            let dir = xdg_config_home().join("fish").join("completions");
            Some((Shell::Fish, dir, "cargo.fish"))
        }
        "bash" => {
            let dir = xdg_data_home().join("bash-completion").join("completions");
            Some((Shell::Bash, dir, "cargo-quality"))
        }
        "zsh" => {
            let dir = xdg_data_home().join("zsh").join("site-functions");
            Some((Shell::Zsh, dir, "_cargo-quality"))
        }
        _ => None
    }
}

/// Installs fish shell completions.
///
/// Uses hardcoded fish completion script.
///
/// # Arguments
///
/// * `comp_file` - Completion file path
///
/// # Returns
///
/// `AppResult<()>` - Ok if installation succeeds
fn install_fish_completions(comp_file: &std::path::Path) -> AppResult<()> {
    let fish_completions = r#"# Completion for cargo qual subcommand
complete -c cargo -n "__fish_seen_subcommand_from qual" -s h -l help -d 'Print help'
complete -c cargo -n "__fish_seen_subcommand_from qual" -f -a "check" -d 'Check code quality'
complete -c cargo -n "__fish_seen_subcommand_from qual" -f -a "fix" -d 'Fix quality issues'
complete -c cargo -n "__fish_seen_subcommand_from qual" -f -a "format" -d 'Format code'
complete -c cargo -n "__fish_seen_subcommand_from qual" -f -a "fmt" -d 'Run cargo +nightly fmt'
complete -c cargo -n "__fish_seen_subcommand_from qual" -f -a "diff" -d 'Show proposed changes'
complete -c cargo -n "__fish_seen_subcommand_from qual" -f -a "help" -d 'Display help'
complete -c cargo -n "__fish_seen_subcommand_from qual" -f -a "completions" -d 'Generate completions'
complete -c cargo -n "__fish_seen_subcommand_from qual" -f -a "setup" -d 'Setup completions'

# Diff options
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from diff" -s s -l summary -d 'Brief summary'
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from diff" -s i -l interactive -d 'Interactive mode'

# Check options
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from check" -s v -l verbose -d 'Detailed output'

# Fix options
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from fix" -s d -l dry-run -d 'Dry run'

# Completions options
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from completions" -f -a "bash fish zsh powershell elvish"
"#;
    fs::write(comp_file, fish_completions).map_err(IoError::from)?;
    Ok(())
}

/// Installs generated completions for bash/zsh.
///
/// Uses clap_complete to generate shell-specific completions.
///
/// # Arguments
///
/// * `shell` - Shell type
/// * `comp_file` - Completion file path
///
/// # Returns
///
/// `AppResult<()>` - Ok if installation succeeds
fn install_generated_completions(shell: Shell, comp_file: &std::path::Path) -> AppResult<()> {
    use clap::CommandFactory;
    use clap_complete::{Shell as CompShell, generate};
    let mut cmd = QualityArgs::command();
    let comp_shell = match shell {
        Shell::Bash => CompShell::Bash,
        Shell::Zsh => CompShell::Zsh,
        _ => unreachable!()
    };
    let mut file = fs::File::create(comp_file).map_err(IoError::from)?;
    generate(comp_shell, &mut cmd, "cargo-qual", &mut file);
    Ok(())
}

/// Run mod.rs analyzer.
///
/// Finds mod.rs files and optionally fixes them.
///
/// # Arguments
///
/// * `path` - Path to analyze
/// * `fix` - Apply fixes automatically
fn run_mod_rs(path: &str, fix: bool) -> AppResult<()> {
    let result = find_mod_rs_issues(path)?;
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    if result.is_empty() {
        out.write_all(b"No mod.rs files found\n")
            .map_err(IoError::from)?;
        out.flush().map_err(IoError::from)?;
        return Ok(());
    }
    if fix {
        let fixed = fix_all_mod_rs(path)?;
        writeln!(out, "Fixed {} mod.rs files", fixed).map_err(IoError::from)?;
    } else {
        writeln!(out, "Found {} mod.rs files:", result.len()).map_err(IoError::from)?;
        for issue in &result.issues {
            writeln!(
                out,
                "  {} -> {}",
                issue.path.display(),
                issue.suggested.display()
            )
            .map_err(IoError::from)?;
        }
        out.write_all(b"\nRun with --fix to apply changes\n")
            .map_err(IoError::from)?;
    }
    out.flush().map_err(IoError::from)?;
    Ok(())
}

/// Check code quality without modifying files.
///
/// Analyzes all Rust files in the specified path and reports issues found
/// by each analyzer or a specific analyzer if provided. Prints detailed
/// reports for files with issues.
///
/// # Arguments
///
/// * `path` - File or directory path to analyze
/// * `verbose` - Print confirmation for files without issues
/// * `analyzer_name` - Optional analyzer name to run (e.g., "inline_comments")
///
/// # Returns
///
/// `AppResult<bool>` - `Ok(true)` if any issues were found, `Ok(false)` if the
/// code is clean, error on IO or parse failures. The caller maps `true` to a
/// non-zero process exit code so `check` can gate CI.
///
/// # Examples
///
/// ```no_run
/// use cargo_quality::check_quality;
/// check_quality("src/", true, None, false).unwrap();
/// check_quality("src/", false, Some("inline_comments"), true).unwrap();
/// ```
fn check_quality(
    path: &str,
    verbose: bool,
    analyzer_name: Option<&str>,
    color: bool
) -> AppResult<bool> {
    let files = collect_rust_files(path)?;
    let all_analyzers = default_analyzers();
    let analyzers: Vec<_> = if let Some(name) = analyzer_name {
        all_analyzers
            .into_iter()
            .filter(|a| a.name() == name)
            .collect()
    } else {
        all_analyzers
    };
    if let Some(name) = analyzer_name
        && analyzers.is_empty()
        && name != "mod_rs"
    {
        report_unknown_analyzer(name, true)?;
        return Ok(false);
    }
    let mut global_report = GlobalReport::new();
    let should_check_mod_rs = analyzer_name.is_none() || analyzer_name == Some("mod_rs");
    if should_check_mod_rs {
        let mod_rs_result = find_mod_rs_issues(path)?;
        if !mod_rs_result.is_empty() {
            add_mod_rs_to_report(&mod_rs_result, &mut global_report);
        }
    }
    if analyzer_name != Some("mod_rs") {
        for file_path in files {
            let content = fs::read_to_string(&file_path).map_err(IoError::from)?;
            let ast = syn::parse_file(&content).map_err(ParseError::from)?;
            let mut report = Report::new(file_path.display().to_string());
            for analyzer in &analyzers {
                let result = analyzer.analyze(&ast, &content)?;
                report.add_result(analyzer.name().to_string(), result);
            }
            if report.total_issues() > 0 || verbose {
                global_report.add_report(report);
            }
        }
    }
    if global_report.total_issues() > 0 {
        if let Some(analyzer) = analyzer_name {
            print!("{}", global_report.renderer().analyzer(analyzer, color));
        } else if verbose {
            print!("{}", global_report.renderer().verbose(color));
        } else {
            print!("{}", global_report.renderer().compact(color));
        }
    } else {
        print!("{}", global_report.renderer().compact(color));
    }
    Ok(global_report.total_issues() > 0)
}

/// Runs the check command and maps the result to a process exit code.
///
/// # Arguments
///
/// * `path` - File or directory path to analyze
/// * `verbose` - Print confirmation for files without issues
/// * `analyzer_name` - Optional analyzer name to run
/// * `color` - Enable colored output
///
/// # Returns
///
/// `AppResult<i32>` - `1` if any issues were found, `0` otherwise, error on IO
/// or parse failures
fn check_command(
    path: &str,
    verbose: bool,
    analyzer_name: Option<&str>,
    color: bool
) -> AppResult<i32> {
    let has_issues = check_quality(path, verbose, analyzer_name, color)?;
    Ok(i32::from(has_issues))
}

/// Writes the unknown-analyzer error with the list of available analyzers.
///
/// # Arguments
///
/// * `name` - The analyzer name that failed to resolve
/// * `include_mod_rs` - Whether to list `mod_rs` as an available analyzer
///
/// # Returns
///
/// `AppResult<()>` - Ok when the message was written
fn report_unknown_analyzer(name: &str, include_mod_rs: bool) -> AppResult<()> {
    let stderr = io::stderr();
    let mut err = BufWriter::new(stderr.lock());
    writeln!(err, "Unknown analyzer: {}. Available analyzers:", name).map_err(IoError::from)?;
    for analyzer in default_analyzers() {
        writeln!(err, "  - {}", analyzer.name()).map_err(IoError::from)?;
    }
    if include_mod_rs {
        err.write_all(b"  - mod_rs\n").map_err(IoError::from)?;
    }
    err.flush().map_err(IoError::from)?;
    Ok(())
}

/// Adds mod.rs issues to the global report.
///
/// Converts ModRsResult into Report format for unified display.
///
/// # Arguments
///
/// * `mod_rs_result` - Result from mod_rs analysis
/// * `global_report` - Global report to add issues to
fn add_mod_rs_to_report(mod_rs_result: &ModRsResult, global_report: &mut GlobalReport) {
    for issue in &mod_rs_result.issues {
        let mut report = Report::new(issue.path.display().to_string());
        let analysis_result = AnalysisResult {
            issues:        vec![Issue::new(
                issue.diagnostic.line,
                issue.diagnostic.column,
                issue.diagnostic.message.clone(),
                Fix::Simple(issue.suggested.display().to_string())
            )],
            fixable_count: 1
        };
        report.add_result("mod_rs".to_string(), analysis_result);
        global_report.add_report(report);
    }
}

/// Fix quality issues automatically.
///
/// Applies automatic fixes from all analyzers or a specific analyzer to Rust
/// files in the specified path. Can run in dry-run mode to preview changes
/// without modifying files.
///
/// # Arguments
///
/// * `path` - File or directory path to fix
/// * `dry_run` - If true, report fixes but do not modify files
/// * `analyzer_name` - Optional analyzer name to run (e.g., "path_import")
///
/// # Returns
///
/// `AppResult<()>` - Ok if fixes applied successfully, error on IO or parse
/// failures
///
/// # Examples
///
/// ```no_run
/// use cargo_quality::fix_quality;
/// fix_quality("src/", true, None).unwrap();
/// fix_quality("src/", false, Some("path_import")).unwrap();
/// ```
fn fix_quality(path: &str, dry_run: bool, analyzer_name: Option<&str>) -> AppResult<()> {
    let all_analyzers = default_analyzers();
    let analyzers: Vec<_> = if let Some(name) = analyzer_name {
        all_analyzers
            .into_iter()
            .filter(|a| a.name() == name)
            .collect()
    } else {
        all_analyzers
    };
    if let Some(name) = analyzer_name
        && analyzers.is_empty()
        && name != "mod_rs"
    {
        report_unknown_analyzer(name, true)?;
        return Ok(());
    }
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let should_fix_mod_rs = analyzer_name.is_none() || analyzer_name == Some("mod_rs");
    if should_fix_mod_rs {
        let mod_rs_result = find_mod_rs_issues(path)?;
        if !mod_rs_result.is_empty() {
            if dry_run {
                for issue in &mod_rs_result.issues {
                    writeln!(
                        out,
                        "Would fix: {} -> {}",
                        issue.path.display(),
                        issue.suggested.display()
                    )
                    .map_err(IoError::from)?;
                }
            } else {
                let fixed = fix_all_mod_rs(path)?;
                if fixed > 0 {
                    writeln!(out, "Fixed {} mod.rs files", fixed).map_err(IoError::from)?;
                }
            }
        }
    }
    if analyzer_name != Some("mod_rs") {
        let files = collect_rust_files(path)?;
        let mut suggestions = Vec::new();
        for file_path in files {
            let content = fs::read_to_string(&file_path).map_err(IoError::from)?;
            let ast = syn::parse_file(&content).map_err(ParseError::from)?;
            suggestions.clear();
            for analyzer in &analyzers {
                suggestions.extend(analyzer.suggestions(&ast, &content)?);
            }
            let fixed = suggestions.len();
            if fixed == 0 {
                continue;
            }
            if dry_run {
                writeln!(out, "Would fix {} issues in {}", fixed, file_path.display())
                    .map_err(IoError::from)?;
                continue;
            }
            let updated = fixer::apply_suggestions(&content, &suggestions[..]);
            fs::write(&file_path, updated).map_err(IoError::from)?;
            writeln!(out, "Fixed {} issues in {}", fixed, file_path.display())
                .map_err(IoError::from)?;
        }
    }
    out.flush().map_err(IoError::from)?;
    Ok(())
}

/// Format code according to quality rules.
///
/// Wrapper around `fix_quality` that applies all fixes without dry-run mode.
///
/// # Arguments
///
/// * `path` - File or directory path to format
///
/// # Returns
///
/// `AppResult<()>` - Ok if formatting succeeds, error otherwise
fn format_quality(path: &str) -> AppResult<()> {
    fix_quality(path, false, None)
}

/// Show diff of proposed quality fixes.
///
/// Displays changes that would be made by quality analyzers. Supports three
/// modes:
/// - Full: Complete unified diff output
/// - Summary: Brief statistics by file and analyzer
/// - Interactive: User selects which changes to apply
///
/// # Arguments
///
/// * `path` - File or directory path to analyze
/// * `summary` - Show brief summary instead of full diff
/// * `interactive` - Enable interactive mode for selecting changes
/// * `analyzer_name` - Optional analyzer name to run (e.g., "path_import")
///
/// # Returns
///
/// `AppResult<()>` - Ok if diff generated successfully, error otherwise
///
/// # Examples
///
/// ```no_run
/// use cargo_quality::run_diff;
/// run_diff("src/", false, false, None, false).unwrap();
/// run_diff("src/", true, false, Some("path_import"), false).unwrap();
/// ```
fn run_diff(
    path: &str,
    summary: bool,
    interactive: bool,
    analyzer_name: Option<&str>,
    color: bool
) -> AppResult<()> {
    let files = collect_rust_files(path)?;
    let all_analyzers = default_analyzers();
    let analyzers: Vec<_> = if let Some(name) = analyzer_name {
        all_analyzers
            .into_iter()
            .filter(|a| a.name() == name)
            .collect()
    } else {
        all_analyzers
    };
    if let Some(name) = analyzer_name
        && analyzers.is_empty()
    {
        report_unknown_analyzer(name, false)?;
        return Ok(());
    }
    let mut result = DiffResult::new();
    {
        let stderr = io::stderr();
        let mut err = BufWriter::new(stderr.lock());
        for file_path in files {
            let Some(path_str) = file_path.to_str() else {
                writeln!(err, "Skipping non-UTF-8 path: {}", file_path.display())
                    .map_err(IoError::from)?;
                continue;
            };
            let file_diff = generate_diff(path_str, &analyzers)?;
            result.add_file(file_diff);
        }
        err.flush().map_err(IoError::from)?;
    }
    if result.total_changes() == 0 {
        io::stdout()
            .lock()
            .write_all(b"No changes proposed\n")
            .map_err(IoError::from)?;
        return Ok(());
    }
    if summary {
        show_summary(&result, color);
    } else if interactive {
        let selected = show_interactive(&result, color)?;
        if selected.total_changes() > 0 {
            let applied = apply_diff(&selected)?;
            writeln!(io::stdout().lock(), "Applied {} changes", applied).map_err(IoError::from)?;
        }
    } else {
        show_full(&result, color);
    }
    Ok(())
}

/// Run the split command.
///
/// # Notes
///
/// - Apply CLI overrides
/// - For dry run recursive, just list files that would be split
fn run_split(
    path: &str,
    max_lines: usize,
    max_impl_lines: usize,
    strategy: &str,
    snake_case: bool,
    verify: bool,
    dry_run_flag: bool,
    recursive: bool,
    pure_lines: bool,
    config_path: Option<&str>
) -> AppResult<()> {
    use std::{
        io::{self, BufWriter, Write},
        path::Path
    };
    let mut config = if let Some(config_path) = config_path {
        SplitConfig::from_file(&Path::new(config_path).to_path_buf())?
    } else {
        SplitConfig::default()
    };
    config.max_lines = max_lines;
    config.max_impl_lines = max_impl_lines;
    config.strategy_str = strategy.to_string();
    config.snake_case = snake_case;
    config.verify = verify;
    config.dry_run = dry_run_flag;
    config.use_pure_lines = pure_lines;
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let path_buf = Path::new(path);
    if path_buf.is_dir() && !recursive {
        return Err(AppError::internal("Path is a directory. Use --recursive to split all files in a directory, or specify a single file.".to_string()));
    }
    if dry_run_flag {
        if recursive {
            writeln!(out, "Dry run: would recursively split files in {}", path)
                .map_err(IoError::from)?;
        } else {
            writeln!(out, "Dry run: would split {}", path).map_err(IoError::from)?;
        }
    }
    if recursive {
        if dry_run_flag {
            use ignore::WalkBuilder;
            for entry in WalkBuilder::new(path_buf)
                .follow_links(true)
                .git_ignore(true)
                .git_global(true)
                .git_exclude(true)
                .build()
                .flatten()
            {
                let entry_path = entry.path();
                if entry.file_type().is_some_and(|ft| ft.is_file())
                    && entry_path.extension().and_then(|s| s.to_str()) == Some("rs")
                {
                    if let Ok(src) = read_to_string(entry_path) {
                        let line_count = if config.use_pure_lines {
                            match cargo_quality::pure_code::analyze_pure_code(
                                entry_path,
                                &config.pure_config
                            ) {
                                Ok(stats) => stats.pure_code_lines,
                                Err(_) => src.lines().count()
                            }
                        } else {
                            src.lines().count()
                        };
                        if line_count > config.max_lines {
                            writeln!(
                                out,
                                "Would split {} ({} lines)",
                                entry_path.display(),
                                line_count
                            )
                            .map_err(IoError::from)?;
                        }
                    }
                }
            }
        } else {
            let results = split_recursive(path_buf, &config)?;
            writeln!(out, "Split {} files", results.len()).map_err(IoError::from)?;
            for applied in &results {
                writeln!(out, "  {}", applied.source_path.display()).map_err(IoError::from)?;
            }
        }
    } else {
        if dry_run_flag {
            let plan = dry_run(path_buf, &config)?;
            writeln!(out, "Would create {} module files:", plan.files.len())
                .map_err(IoError::from)?;
            for file in &plan.files {
                writeln!(
                    out,
                    "  {}.rs ({} items)",
                    file.stem,
                    file.item_indices.len()
                )
                .map_err(IoError::from)?;
            }
        } else {
            let applied = split_file(path_buf, &config)?;
            writeln!(
                out,
                "Split {} into {} modules:",
                applied.source_path.display(),
                applied.files.len() - 1
            )
            .map_err(IoError::from)?;
            for file in &applied.files {
                if file != &applied.source_path {
                    writeln!(out, "  {}", file.display()).map_err(IoError::from)?;
                }
            }
        }
    }
    out.flush().map_err(IoError::from)?;
    Ok(())
}

/// Run the lines command to count pure code lines.
fn run_lines(
    path: &str,
    include_docs: bool,
    include_tests: bool,
    include_imports: bool,
    include_mods: bool,
    include_blanks: bool,
    output_format: &str
) -> AppResult<()> {
    use std::path::Path;

    use cargo_quality::file_utils::collect_rust_files;
    let config = PureCodeConfig {
        exclude_docs:    !include_docs,
        exclude_tests:   !include_tests,
        exclude_imports: !include_imports,
        exclude_mods:    !include_mods,
        exclude_blanks:  !include_blanks
    };
    let path_buf = Path::new(path);
    let files = if path_buf.is_file() {
        vec![path_buf.to_path_buf()]
    } else {
        collect_rust_files(path)?
    };
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let mut total_pure = 0;
    let mut total_all = 0;
    for file_path in &files {
        let stats = analyze_pure_code(file_path, &config)?;
        total_pure += stats.pure_code_lines;
        total_all += stats.total_lines;
        if output_format == "json" {
            writeln!(
                out,
                "{{\"file\":\"{file}\",\"total\":{total},\"pure\":{pure},\"tests\":{tests},\"docs\":{docs},\"imports\":{imports},\"mods\":{mods},\"blanks\":{blanks}}}",
                file = file_path.display(),
                total = stats.total_lines,
                pure = stats.pure_code_lines,
                tests = stats.test_lines,
                docs = stats.doc_lines,
                imports = stats.import_lines,
                mods = stats.mod_lines,
                blanks = stats.blank_lines
            ).map_err(IoError::from)?;
        } else {
            writeln!(
                out,
                "{file}: {total} total, {pure} pure ({purity:.1}%), tests={tests}, docs={docs}, imports={imports}, mods={mods}, blanks={blanks}",
                file = file_path.display(),
                total = stats.total_lines,
                pure = stats.pure_code_lines,
                purity = stats.purity_ratio() * 100.0,
                tests = stats.test_lines,
                docs = stats.doc_lines,
                imports = stats.import_lines,
                mods = stats.mod_lines,
                blanks = stats.blank_lines
            ).map_err(IoError::from)?;
        }
    }
    if files.len() > 1 {
        if output_format == "json" {
            writeln!(
                out,
                "{{\"summary\":true,\"files\":{files},\"total\":{total},\"pure\":{pure}}}",
                files = files.len(),
                total = total_all,
                pure = total_pure
            )
            .map_err(IoError::from)?;
        } else {
            let purity = if total_all > 0 {
                total_pure as f64 / total_all as f64 * 100.0
            } else {
                0.0
            };
            writeln!(
                out,
                "\nTotal: {files} files, {total} lines, {pure} pure ({purity:.1}%)",
                files = files.len(),
                total = total_all,
                pure = total_pure,
                purity = purity
            )
            .map_err(IoError::from)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    #[test]
    fn test_install_fish_completions_uses_qual_subcommand() {
        let temp_dir = TempDir::new().unwrap();
        let comp_file = temp_dir.path().join("cargo.fish");
        install_fish_completions(&comp_file).unwrap();
        let content = fs::read_to_string(&comp_file).unwrap();
        assert!(content.contains("__fish_seen_subcommand_from qual"));
        assert!(!content.contains("__fish_seen_subcommand_from quality"));
    }

    #[test]
    fn test_check_quality() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.rs");
        fs::write(
            &file_path,
            "fn main() { let x = std::fs::read_to_string(\"f\"); }"
        )
        .unwrap();
        let result = check_quality(temp_dir.path().to_str().unwrap(), false, None, false);
        assert!(result.unwrap(), "issues present should return true");
    }

    #[test]
    fn test_check_command_exit_codes() {
        let temp_dir = TempDir::new().unwrap();
        let dirty = temp_dir.path().join("dirty.rs");
        fs::write(
            &dirty,
            "fn main() { let x = std::fs::read_to_string(\"f\"); }"
        )
        .unwrap();
        assert_eq!(
            check_command(dirty.to_str().unwrap(), false, None, false).unwrap(),
            1
        );
        let clean = temp_dir.path().join("clean.rs");
        fs::write(&clean, "fn main() {}").unwrap();
        assert_eq!(
            check_command(clean.to_str().unwrap(), false, None, false).unwrap(),
            0
        );
    }

    #[test]
    fn test_check_quality_verbose() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("clean.rs");
        fs::write(&file_path, "fn main() {}").unwrap();
        let result = check_quality(temp_dir.path().to_str().unwrap(), true, None, false);
        assert!(result.is_ok());
    }

    #[test]
    fn test_fix_quality_dry_run() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.rs");
        fs::write(&file_path, "fn main() {}").unwrap();
        let result = fix_quality(temp_dir.path().to_str().unwrap(), true, None);
        assert!(result.is_ok());
    }

    #[test]
    fn test_format_quality() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.rs");
        fs::write(&file_path, "fn main() {}").unwrap();
        let result = format_quality(temp_dir.path().to_str().unwrap());
        assert!(result.is_ok());
    }

    #[test]
    fn test_check_quality_parse_error() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("bad.rs");
        fs::write(&file_path, "fn main() { invalid rust syntax +++").unwrap();
        let result = check_quality(temp_dir.path().to_str().unwrap(), false, None, false);
        assert!(result.is_err());
    }

    #[test]
    fn test_fix_quality_parse_error() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("bad.rs");
        fs::write(&file_path, "fn main() { invalid rust +++").unwrap();
        let result = fix_quality(temp_dir.path().to_str().unwrap(), false, None);
        assert!(result.is_err());
    }

    #[test]
    fn test_fix_quality_with_fixes() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.rs");
        fs::write(
            &file_path,
            "fn main() { let x = std::fs::read_to_string(\"f\"); }"
        )
        .unwrap();
        let result = fix_quality(temp_dir.path().to_str().unwrap(), false, None);
        assert!(result.is_ok());
    }

    #[test]
    fn test_check_quality_no_files() {
        let temp_dir = TempDir::new().unwrap();
        let result = check_quality(temp_dir.path().to_str().unwrap(), false, None, false);
        assert!(!result.unwrap(), "no files means no issues");
    }

    #[test]
    fn test_fix_quality_no_files() {
        let temp_dir = TempDir::new().unwrap();
        let result = fix_quality(temp_dir.path().to_str().unwrap(), true, None);
        assert!(result.is_ok());
    }

    #[test]
    fn test_format_quality_with_changes() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.rs");
        fs::write(
            &file_path,
            "fn main() { let x = std::fs::read_to_string(\"f\"); }"
        )
        .unwrap();
        let result = format_quality(temp_dir.path().to_str().unwrap());
        assert!(result.is_ok());
    }

    #[test]
    fn test_run_diff_full() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.rs");
        fs::write(
            &file_path,
            "fn main() { let x = std::fs::read_to_string(\"f\"); }"
        )
        .unwrap();
        let result = run_diff(temp_dir.path().to_str().unwrap(), false, false, None, false);
        assert!(result.is_ok());
    }

    #[test]
    fn test_run_diff_summary() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.rs");
        fs::write(
            &file_path,
            "fn main() { let x = std::fs::read_to_string(\"f\"); }"
        )
        .unwrap();
        let result = run_diff(temp_dir.path().to_str().unwrap(), true, false, None, false);
        assert!(result.is_ok());
    }

    #[test]
    fn test_run_diff_no_changes() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.rs");
        fs::write(&file_path, "fn main() {}").unwrap();
        let result = run_diff(temp_dir.path().to_str().unwrap(), false, false, None, false);
        assert!(result.is_ok());
    }

    #[test]
    fn test_run_diff_parse_error() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.rs");
        fs::write(&file_path, "fn main() { invalid +++").unwrap();
        let result = run_diff(temp_dir.path().to_str().unwrap(), false, false, None, false);
        assert!(result.is_err());
    }
}
