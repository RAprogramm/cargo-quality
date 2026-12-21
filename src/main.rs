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
    io::{self, BufWriter, Write, stdout},
    path::{Path, PathBuf},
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
    splitter::{
        SplitConfig,
        config::CliOverrides,
        preview::{preview_file, preview_recursive},
        split_recursive,
        watch::{WatchConfig, watch_and_split}
    }
};
use masterror::{AppError, AppResult};
use serde_json::json;

mod help;
mod release;

/// # Notes
///
/// - Initialize tracing subscriber
fn main() -> AppResult<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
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
            path
        } => formatter::format_code_at(Path::new(&path))?,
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
            max_item_lines,
            min_items_per_module,
            strategy,
            snake_case,
            verify,
            dry_run,
            recursive,
            pure_lines,
            module_name_template,
            keep_together,
            exclude_patterns,
            config
        } => run_split_with_options(
            &path,
            max_lines,
            max_impl_lines,
            max_item_lines,
            min_items_per_module,
            strategy,
            snake_case,
            verify,
            dry_run,
            recursive,
            pure_lines,
            module_name_template,
            keep_together,
            exclude_patterns,
            config.as_deref()
        )?,
        Command::Watch {
            path,
            max_lines,
            max_impl_lines,
            max_item_lines,
            min_items_per_module,
            strategy,
            snake_case,
            verify,
            debounce_ms,
            no_recursive,
            config,
            pure_lines,
            module_name_template,
            keep_together,
            exclude_patterns
        } => {
            let keep_together = (!keep_together.is_empty()).then_some(keep_together);
            let exclude_patterns = (!exclude_patterns.is_empty()).then_some(exclude_patterns);
            let config = build_split_config(
                max_lines,
                max_impl_lines,
                max_item_lines,
                min_items_per_module,
                strategy,
                snake_case,
                verify,
                None,
                pure_lines,
                module_name_template,
                keep_together,
                exclude_patterns,
                config.as_deref()
            )?;
            let watch_config = WatchConfig {
                debounce_ms,
                recursive: !no_recursive
            };
            watch_and_split(Path::new(&path), &config, watch_config)?
        }
        Command::Lines {
            path,
            include_docs,
            include_tests,
            include_imports,
            include_mods,
            include_blanks,
            min_lines,
            sort,
            format
        } => run_lines(
            &path,
            include_docs,
            include_tests,
            include_imports,
            include_mods,
            include_blanks,
            min_lines,
            &sort,
            &format
        )?,
        Command::Release {
            bump,
            dry_run,
            skip_checks
        } => release::run_release(&bump, dry_run, skip_checks)?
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
    use clap_complete_nushell::Nushell as NushellGenerator;
    let mut cmd = QualityArgs::command();
    let bin_name = "cargo-qual";
    match shell {
        Shell::Bash => generate(CompShell::Bash, &mut cmd, bin_name, &mut stdout()),
        Shell::Fish => generate(CompShell::Fish, &mut cmd, bin_name, &mut stdout()),
        Shell::Zsh => generate(CompShell::Zsh, &mut cmd, bin_name, &mut stdout()),
        Shell::PowerShell => generate(CompShell::PowerShell, &mut cmd, bin_name, &mut stdout()),
        Shell::Elvish => generate(CompShell::Elvish, &mut cmd, bin_name, &mut stdout()),
        Shell::Nushell => generate(NushellGenerator, &mut cmd, bin_name, &mut stdout())
    }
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
        write!(
            out,
            concat!(
                "Supported shells: bash, fish, zsh, nushell, elvish, powershell\n\n",
                "Manual installation:\n",
                "  cargo qual completions <shell> > <completion-file>\n"
            )
        )
        .map_err(IoError::from)?;
        return Ok(());
    };
    fs::create_dir_all(&comp_dir).map_err(IoError::from)?;
    let comp_file = comp_dir.join(file_name);
    let shell_kind = shell.clone();
    if shell_name == "fish" {
        install_fish_completions(&comp_file)?;
    } else {
        install_generated_completions(shell, &comp_file)?;
    }
    match shell_kind {
        Shell::Nushell => writeln!(
            out,
            concat!(
                "✓ nushell completions installed to: {comp_file}\n\n",
                "Add this line to your nushell config (nu -c '$env.config-path'):\n",
                "  use {comp_file}\n\n",
                "Completions will be available after restarting nushell"
            ),
            comp_file = comp_file.display()
        ),
        Shell::Elvish => writeln!(
            out,
            concat!(
                "✓ elvish completions installed to: {comp_file}\n\n",
                "Add this line to your rc.elv:\n",
                "  source {comp_file}\n\n",
                "Completions will be available after restarting elvish"
            ),
            comp_file = comp_file.display()
        ),
        Shell::PowerShell => writeln!(
            out,
            concat!(
                "✓ powershell completions installed to: {comp_file}\n\n",
                "Add this line to your $PROFILE:\n",
                "  . {comp_file}\n\n",
                "Completions will be available after restarting powershell"
            ),
            comp_file = comp_file.display()
        ),
        _ => writeln!(
            out,
            concat!(
                "✓ {shell_name} completions installed to: {comp_file}\n\n",
                "Completions will be available in new {shell_name} sessions\n",
                "Or run: source {comp_file}"
            ),
            shell_name = shell_name,
            comp_file = comp_file.display()
        )
    }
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
        "nu" | "nushell" => {
            let dir = xdg_config_home().join("nushell").join("completions");
            Some((Shell::Nushell, dir, "cargo-qual.nu"))
        }
        "elvish" => {
            let dir = xdg_config_home().join("elvish").join("lib");
            Some((Shell::Elvish, dir, "cargo-qual.elv"))
        }
        "pwsh" | "powershell" => {
            powershell_profile_dir().map(|dir| (Shell::PowerShell, dir, "cargo-qual.ps1"))
        }
        _ => None
    }
}

/// Resolves the PowerShell profile directory via pwsh.
///
/// Returns None when pwsh is unavailable or fails.
///
/// # Returns
///
/// Directory containing the PowerShell profile, when resolvable
fn powershell_profile_dir() -> Option<PathBuf> {
    use std::process::Command;
    let output = Command::new("pwsh")
        .args(["-NoProfile", "-Command", "Split-Path $PROFILE"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let dir = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if dir.is_empty() {
        None
    } else {
        Some(PathBuf::from(dir))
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
complete -c cargo -n "__fish_seen_subcommand_from qual" -f -a "diff" -d 'Show changes'
complete -c cargo -n "__fish_seen_subcommand_from qual" -f -a "help" -d 'Display help'
complete -c cargo -n "__fish_seen_subcommand_from qual" -f -a "mod-rs" -d 'Fix mod.rs files'
complete -c cargo -n "__fish_seen_subcommand_from qual" -f -a "split" -d 'Split large files'
complete -c cargo -n "__fish_seen_subcommand_from qual" -f -a "lines" -d 'Count pure lines'
complete -c cargo -n "__fish_seen_subcommand_from qual" \
  -f -a "completions" -d 'Generate completions'
complete -c cargo -n "__fish_seen_subcommand_from qual" -f -a "setup" -d 'Setup completions'

# Diff options
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from diff" \
  -s s -l summary -d 'Brief summary'
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from diff" \
  -s i -l interactive -d 'Interactive mode'

# Check options
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from check" \
  -s v -l verbose -d 'Detailed output'

# Fix options
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from fix" \
  -s d -l dry-run -d 'Dry run'

# Split options
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from split" \
  -s d -l dry-run -d 'Dry run'
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from split" \
  -s r -l recursive -d 'Split recursively'
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from split" \
  -l max-lines -d 'Maximum lines'
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from split" \
  -l pure-lines -d 'Use pure lines'

# Lines options
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from lines" \
  -l min-lines -d 'Minimum total lines'
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from lines" \
  -l sort -d 'Sort order'
complete -c cargo -n "__fish_seen_subcommand_from qual; and __fish_seen_subcommand_from lines" \
  -l format -d 'Output format'

# Completions options
complete -c cargo -n "__fish_seen_subcommand_from qual; and \
__fish_seen_subcommand_from completions" \
  -f -a "bash fish zsh powershell elvish"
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
    use clap_complete_nushell::Nushell as NushellGenerator;
    let mut cmd = QualityArgs::command();
    let mut file = fs::File::create(comp_file).map_err(IoError::from)?;
    match shell {
        Shell::Bash => generate(CompShell::Bash, &mut cmd, "cargo-qual", &mut file),
        Shell::Zsh => generate(CompShell::Zsh, &mut cmd, "cargo-qual", &mut file),
        Shell::Nushell => generate(NushellGenerator, &mut cmd, "cargo-qual", &mut file),
        Shell::PowerShell => generate(CompShell::PowerShell, &mut cmd, "cargo-qual", &mut file),
        Shell::Elvish => generate(CompShell::Elvish, &mut cmd, "cargo-qual", &mut file),
        Shell::Fish => unreachable!()
    }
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
            print!("{}", global_report.renderer().detailed(color));
        } else {
            print!("{}", global_report.renderer().grouped(color));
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

/// Build SplitConfig from CLI overrides.
fn build_split_config(
    max_lines: Option<usize>,
    max_impl_lines: Option<usize>,
    max_item_lines: Option<usize>,
    min_items_per_module: Option<usize>,
    strategy: Option<String>,
    snake_case: Option<bool>,
    verify: Option<bool>,
    dry_run: Option<bool>,
    pure_lines: Option<bool>,
    module_name_template: Option<String>,
    keep_together: Option<Vec<String>>,
    exclude_patterns: Option<Vec<String>>,
    config_path: Option<&str>
) -> Result<SplitConfig, AppError> {
    let mut config = if let Some(config_path) = config_path {
        SplitConfig::from_file(&Path::new(config_path).to_path_buf())?
    } else {
        SplitConfig::default()
    };
    let overrides = CliOverrides {
        max_lines,
        max_impl_lines,
        max_item_lines,
        min_items_per_module,
        strategy,
        snake_case,
        verify,
        dry_run,
        pure_lines,
        module_name_template,
        keep_together,
        exclude_patterns
    };
    config.merge_cli(&overrides);
    Ok(config)
}

/// Run the split command.
///
/// # Notes
///
/// - Apply CLI overrides
/// - Dry runs report scanned files, oversized candidates, and planned modules
/// - Recursive and single-file splits share the same preview thresholds
#[cfg(test)]
fn run_split(
    path: &str,
    max_lines: Option<usize>,
    max_impl_lines: Option<usize>,
    strategy: Option<String>,
    snake_case: Option<bool>,
    verify: Option<bool>,
    dry_run_flag: bool,
    recursive: bool,
    pure_lines: Option<bool>,
    config_path: Option<&str>
) -> AppResult<()> {
    run_split_with_options(
        path,
        max_lines,
        max_impl_lines,
        None,
        None,
        strategy,
        snake_case,
        verify,
        dry_run_flag,
        recursive,
        pure_lines,
        None,
        Vec::new(),
        Vec::new(),
        config_path
    )
}

fn run_split_with_options(
    path: &str,
    max_lines: Option<usize>,
    max_impl_lines: Option<usize>,
    max_item_lines: Option<usize>,
    min_items_per_module: Option<usize>,
    strategy: Option<String>,
    snake_case: Option<bool>,
    verify: Option<bool>,
    dry_run_flag: bool,
    recursive: bool,
    pure_lines: Option<bool>,
    module_name_template: Option<String>,
    keep_together: Vec<String>,
    exclude_patterns: Vec<String>,
    config_path: Option<&str>
) -> AppResult<()> {
    let keep_together = (!keep_together.is_empty()).then_some(keep_together);
    let exclude_patterns = (!exclude_patterns.is_empty()).then_some(exclude_patterns);
    let config = build_split_config(
        max_lines,
        max_impl_lines,
        max_item_lines,
        min_items_per_module,
        strategy,
        snake_case,
        verify,
        dry_run_flag.then_some(true),
        pure_lines,
        module_name_template,
        keep_together,
        exclude_patterns,
        config_path
    )?;
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let path_buf = Path::new(path);
    if path_buf.is_dir() && !recursive {
        return Err(AppError::internal(
            concat!(
                "Path is a directory. Use --recursive to split all files ",
                "in a directory, or specify a single file."
            )
            .to_string()
        ));
    }
    if config.dry_run {
        writeln!(out, "Dry run: no files will be written").map_err(IoError::from)?;
        if recursive {
            let report = preview_recursive(path_buf, &config)?;
            write!(out, "{report}").map_err(IoError::from)?;
        } else {
            let preview = preview_file(path_buf, &config)?;
            write!(out, "{preview}").map_err(IoError::from)?;
        }
        out.flush().map_err(IoError::from)?;
        return Ok(());
    }
    if recursive {
        let results = split_recursive(path_buf, &config)?;
        writeln!(out, "Split {} files", results.len()).map_err(IoError::from)?;
        for applied in &results {
            writeln!(out, "  {}", applied.source_path.display()).map_err(IoError::from)?;
        }
    } else {
        let preview = preview_file(path_buf, &config)?;
        if !preview.required {
            write!(out, "{preview}").map_err(IoError::from)?;
            out.flush().map_err(IoError::from)?;
            return Ok(());
        }
        let applied = preview.apply(&config)?;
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
    min_lines: usize,
    sort_by: &str,
    output_format: &str
) -> AppResult<()> {
    let config = PureCodeConfig {
        exclude_docs:    !include_docs,
        exclude_tests:   !include_tests,
        exclude_imports: !include_imports,
        exclude_mods:    !include_mods,
        exclude_blanks:  !include_blanks
    };
    let path_buf = Path::new(path);
    if !matches!(sort_by, "path" | "total" | "pure") {
        return Err(AppError::validation(format!(
            "Unknown sort mode: {sort_by}. Use path, total, or pure."
        )));
    }
    if !path_buf.exists() {
        return Err(AppError::validation(format!(
            "Path does not exist: {}",
            path_buf.display()
        )));
    }
    let files = if path_buf.is_file() {
        vec![path_buf.to_path_buf()]
    } else {
        collect_rust_files(path)?
    };
    let mut reports = Vec::with_capacity(files.len());
    for file_path in &files {
        let stats = analyze_pure_code(file_path, &config)?;
        reports.push((file_path.clone(), stats));
    }
    let scanned_files = reports.len();
    reports.retain(|(_, stats)| stats.total_lines >= min_lines);
    match sort_by {
        "path" => reports.sort_by(|left, right| left.0.cmp(&right.0)),
        "total" => reports.sort_by(|left, right| {
            right
                .1
                .total_lines
                .cmp(&left.1.total_lines)
                .then_with(|| left.0.cmp(&right.0))
        }),
        _ => reports.sort_by(|left, right| {
            right
                .1
                .pure_code_lines
                .cmp(&left.1.pure_code_lines)
                .then_with(|| left.0.cmp(&right.0))
        })
    }
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let total_pure: usize = reports.iter().map(|(_, stats)| stats.pure_code_lines).sum();
    let total_all: usize = reports.iter().map(|(_, stats)| stats.total_lines).sum();
    for (file_path, stats) in &reports {
        if output_format == "json" {
            let entry = json!({
                "file": file_path.display().to_string(),
                "total": stats.total_lines,
                "pure": stats.pure_code_lines,
                "tests": stats.test_lines,
                "docs": stats.doc_lines,
                "imports": stats.import_lines,
                "mods": stats.mod_lines,
                "blanks": stats.blank_lines
            });
            writeln!(out, "{entry}").map_err(IoError::from)?;
        } else {
            writeln!(
                out,
                concat!(
                    "{file}: {total} total, {pure} pure ({purity:.1}%), ",
                    "tests={tests}, docs={docs}, imports={imports}, ",
                    "mods={mods}, blanks={blanks}"
                ),
                file = file_path.display(),
                total = stats.total_lines,
                pure = stats.pure_code_lines,
                purity = stats.purity_ratio() * 100.0,
                tests = stats.test_lines,
                docs = stats.doc_lines,
                imports = stats.import_lines,
                mods = stats.mod_lines,
                blanks = stats.blank_lines
            )
            .map_err(IoError::from)?;
        }
    }
    if scanned_files > 1 || min_lines > 0 {
        let purity = if total_all > 0 {
            total_pure as f64 / total_all as f64 * 100.0
        } else {
            0.0
        };
        if output_format == "json" {
            let summary = json!({
                "summary": true,
                "files": reports.len(),
                "scanned": scanned_files,
                "total": total_all,
                "pure": total_pure
            });
            writeln!(out, "{summary}").map_err(IoError::from)?;
        } else if min_lines > 0 {
            writeln!(
                out,
                "\nMatched: {files} of {scanned} files, {total} lines, {pure} pure ({purity:.1}%)",
                files = reports.len(),
                scanned = scanned_files,
                total = total_all,
                pure = total_pure,
                purity = purity
            )
            .map_err(IoError::from)?;
        } else {
            writeln!(
                out,
                "\nTotal: {files} files, {total} lines, {pure} pure ({purity:.1}%)",
                files = reports.len(),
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
    use std::{env::var, fs};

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
    fn test_run_lines_rejects_missing_path() {
        let temp_dir = TempDir::new().unwrap();
        let missing = temp_dir.path().join("missing.rs");
        let result = run_lines(
            missing.to_str().unwrap(),
            false,
            false,
            false,
            false,
            false,
            0,
            "path",
            "text"
        );
        assert!(result.is_err());
    }

    #[test]
    fn test_run_lines_rejects_unknown_sort() {
        let temp_dir = TempDir::new().unwrap();
        let result = run_lines(
            temp_dir.path().to_str().unwrap(),
            false,
            false,
            false,
            false,
            false,
            0,
            "bogus",
            "text"
        );
        assert!(result.is_err());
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

    /// Rust source that triggers the path import analyzer.
    const DIRTY_SOURCE: &str = "fn main() {\n    let _ = std::fs::read_to_string(\"f\");\n}\n";

    /// Rust source without analyzer findings.
    const CLEAN_SOURCE: &str = "fn main() {}\n";

    /// Writes a file with the given content and returns its path.
    fn write_file(dir: &Path, name: &str, content: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, content).unwrap();
        path
    }

    /// Creates a project directory that contains a single `mod.rs` file.
    fn mod_rs_project() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let sub_dir = temp_dir.path().join("helpers");
        fs::create_dir(&sub_dir).unwrap();
        let mod_rs = sub_dir.join("mod.rs");
        fs::write(&mod_rs, "pub fn helper() {}\n").unwrap();
        (temp_dir, mod_rs)
    }

    /// Creates a project directory with one file that has analyzer findings.
    fn dirty_project() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let file = write_file(temp_dir.path(), "dirty.rs", DIRTY_SOURCE);
        (temp_dir, file)
    }

    /// Writes a split configuration file and returns its path.
    fn write_config(dir: &Path, body: &str) -> PathBuf {
        let path = dir.join("split.toml");
        fs::write(&path, body).unwrap();
        path
    }

    #[test]
    fn completion_config_supports_fish_bash_zsh_nushell_and_elvish() {
        let fish = completion_config("fish").unwrap();
        assert!(matches!(fish.0, Shell::Fish));
        assert_eq!(fish.2, "cargo.fish");
        assert!(fish.1.ends_with("fish/completions"));
        let bash = completion_config("bash").unwrap();
        assert!(matches!(bash.0, Shell::Bash));
        assert_eq!(bash.2, "cargo-quality");
        assert!(bash.1.ends_with("bash-completion/completions"));
        let zsh = completion_config("zsh").unwrap();
        assert!(matches!(zsh.0, Shell::Zsh));
        assert_eq!(zsh.2, "_cargo-quality");
        assert!(zsh.1.ends_with("zsh/site-functions"));
        let nushell = completion_config("nu").unwrap();
        assert!(matches!(nushell.0, Shell::Nushell));
        assert_eq!(nushell.2, "cargo-qual.nu");
        assert!(nushell.1.ends_with("nushell/completions"));
        assert!(matches!(
            completion_config("nushell").unwrap().0,
            Shell::Nushell
        ));
        let elvish = completion_config("elvish").unwrap();
        assert!(matches!(elvish.0, Shell::Elvish));
        assert_eq!(elvish.2, "cargo-qual.elv");
        assert!(elvish.1.ends_with("elvish/lib"));
        let pwsh_available = std::process::Command::new("pwsh")
            .arg("--version")
            .output()
            .is_ok();
        assert_eq!(completion_config("powershell").is_some(), pwsh_available);
        assert_eq!(completion_config("pwsh").is_some(), pwsh_available);
        assert!(completion_config("").is_none());
    }

    #[test]
    fn detect_shell_reports_the_shell_basename() {
        let detected = detect_shell();
        match var("SHELL") {
            Ok(shell) => {
                let expected = Path::new(&shell)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("sh");
                assert_eq!(detected, expected);
            }
            Err(_) => assert_eq!(detected, "sh")
        }
        assert!(!detected.is_empty());
    }

    #[test]
    fn home_dir_reflects_the_home_variable() {
        let detected = home_dir();
        match var("HOME") {
            Ok(value) => assert_eq!(detected, value),
            Err(_) => assert_eq!(detected, "~")
        }
        assert!(!detected.is_empty());
    }

    #[test]
    fn xdg_config_home_prefers_the_explicit_variable() {
        let detected = xdg_config_home();
        match var("XDG_CONFIG_HOME") {
            Ok(value) => assert_eq!(detected, PathBuf::from(value)),
            Err(_) => assert!(detected.ends_with(".config"))
        }
        assert!(!detected.as_os_str().is_empty());
    }

    #[test]
    fn xdg_data_home_prefers_the_explicit_variable() {
        let detected = xdg_data_home();
        match var("XDG_DATA_HOME") {
            Ok(value) => assert_eq!(detected, PathBuf::from(value)),
            Err(_) => assert!(detected.ends_with(".local/share"))
        }
        assert!(!detected.as_os_str().is_empty());
    }

    #[test]
    fn install_generated_completions_writes_a_bash_script() {
        let temp_dir = TempDir::new().unwrap();
        let comp_file = temp_dir.path().join("cargo-quality");
        install_generated_completions(Shell::Bash, &comp_file).unwrap();
        let content = fs::read_to_string(&comp_file).unwrap();
        assert!(!content.is_empty());
        assert!(content.contains("cargo-qual"));
    }

    #[test]
    fn install_generated_completions_writes_a_zsh_script() {
        let temp_dir = TempDir::new().unwrap();
        let comp_file = temp_dir.path().join("_cargo-quality");
        install_generated_completions(Shell::Zsh, &comp_file).unwrap();
        let content = fs::read_to_string(&comp_file).unwrap();
        assert!(!content.is_empty());
        assert!(content.contains("cargo-qual"));
    }

    #[test]
    fn install_generated_completions_writes_a_nushell_script() {
        let temp_dir = TempDir::new().unwrap();
        let comp_file = temp_dir.path().join("cargo-qual.nu");
        install_generated_completions(Shell::Nushell, &comp_file).unwrap();
        let content = fs::read_to_string(&comp_file).unwrap();
        assert!(!content.is_empty());
        assert!(content.contains("export extern cargo-qual"));
        assert!(content.contains("export extern \"cargo-qual check\""));
        assert!(content.contains("export use completions *"));
    }

    #[test]
    fn install_generated_completions_writes_an_elvish_script() {
        let temp_dir = TempDir::new().unwrap();
        let comp_file = temp_dir.path().join("cargo-qual.elv");
        install_generated_completions(Shell::Elvish, &comp_file).unwrap();
        let content = fs::read_to_string(&comp_file).unwrap();
        assert!(!content.is_empty());
        assert!(content.contains("edit:completion:arg-completer"));
    }

    #[test]
    fn install_generated_completions_writes_a_powershell_script() {
        let temp_dir = TempDir::new().unwrap();
        let comp_file = temp_dir.path().join("cargo-qual.ps1");
        install_generated_completions(Shell::PowerShell, &comp_file).unwrap();
        let content = fs::read_to_string(&comp_file).unwrap();
        assert!(!content.is_empty());
        assert!(content.contains("Register-ArgumentCompleter"));
    }

    #[test]
    fn install_generated_completions_reports_a_missing_directory() {
        let temp_dir = TempDir::new().unwrap();
        let comp_file = temp_dir.path().join("missing").join("cargo-quality");
        let result = install_generated_completions(Shell::Bash, &comp_file);
        assert!(result.is_err());
        assert!(!comp_file.exists());
    }

    #[test]
    #[should_panic]
    fn install_generated_completions_rejects_unsupported_shells() {
        let temp_dir = TempDir::new().unwrap();
        let comp_file = temp_dir.path().join("cargo.fish");
        let _ = install_generated_completions(Shell::Fish, &comp_file);
    }

    #[test]
    fn generate_completions_supports_every_shell() {
        use clap::CommandFactory;
        let command = QualityArgs::command();
        let names: Vec<String> = command
            .get_subcommands()
            .map(|sub| sub.get_name().to_string())
            .collect();
        assert!(names.contains(&"check".to_string()));
        assert!(names.contains(&"completions".to_string()));
        assert!(!names.contains(&"missing".to_string()));
        for shell in [
            Shell::Bash,
            Shell::Fish,
            Shell::Zsh,
            Shell::PowerShell,
            Shell::Elvish,
            Shell::Nushell
        ] {
            generate_completions(shell);
        }
    }

    #[test]
    fn run_mod_rs_reports_when_no_mod_rs_file_exists() {
        let temp_dir = TempDir::new().unwrap();
        write_file(temp_dir.path(), "lib.rs", CLEAN_SOURCE);
        run_mod_rs(temp_dir.path().to_str().unwrap(), false).unwrap();
        let entries: Vec<_> = fs::read_dir(temp_dir.path()).unwrap().collect();
        assert_eq!(entries.len(), 1);
    }

    #[test]
    fn run_mod_rs_lists_found_files_without_fixing_them() {
        let (temp_dir, mod_rs) = mod_rs_project();
        run_mod_rs(temp_dir.path().to_str().unwrap(), false).unwrap();
        assert!(mod_rs.exists());
        assert!(!temp_dir.path().join("helpers.rs").exists());
    }

    #[test]
    fn run_mod_rs_fixes_found_files() {
        let (temp_dir, mod_rs) = mod_rs_project();
        run_mod_rs(temp_dir.path().to_str().unwrap(), true).unwrap();
        assert!(!mod_rs.exists());
        let fixed = temp_dir.path().join("helpers.rs");
        assert!(fixed.exists());
        assert_eq!(fs::read_to_string(&fixed).unwrap(), "pub fn helper() {}\n");
    }

    #[test]
    fn run_mod_rs_keeps_files_when_the_target_exists() {
        let (temp_dir, mod_rs) = mod_rs_project();
        let target = temp_dir.path().join("helpers.rs");
        fs::write(&target, "KEEP\n").unwrap();
        run_mod_rs(temp_dir.path().to_str().unwrap(), true).unwrap();
        assert!(mod_rs.exists());
        assert_eq!(fs::read_to_string(&target).unwrap(), "KEEP\n");
    }

    #[test]
    fn check_quality_reports_mod_rs_issues() {
        let (temp_dir, _mod_rs) = mod_rs_project();
        let found = check_quality(temp_dir.path().to_str().unwrap(), false, None, false);
        assert!(found.unwrap());
        let clean_dir = TempDir::new().unwrap();
        let clean = check_quality(clean_dir.path().to_str().unwrap(), false, None, false);
        assert!(!clean.unwrap());
    }

    #[test]
    fn check_quality_supports_the_mod_rs_analyzer() {
        let (temp_dir, _mod_rs) = mod_rs_project();
        let found = check_quality(
            temp_dir.path().to_str().unwrap(),
            false,
            Some("mod_rs"),
            false
        );
        assert!(found.unwrap());
        let clean_dir = TempDir::new().unwrap();
        let clean = check_quality(
            clean_dir.path().to_str().unwrap(),
            false,
            Some("mod_rs"),
            false
        );
        assert!(!clean.unwrap());
    }

    #[test]
    fn check_quality_supports_a_single_analyzer() {
        let (temp_dir, _file) = dirty_project();
        let found = check_quality(
            temp_dir.path().to_str().unwrap(),
            false,
            Some("path_import"),
            false
        );
        assert!(found.unwrap());
        let clean_dir = TempDir::new().unwrap();
        write_file(clean_dir.path(), "clean.rs", CLEAN_SOURCE);
        let clean = check_quality(
            clean_dir.path().to_str().unwrap(),
            false,
            Some("path_import"),
            false
        );
        assert!(!clean.unwrap());
    }

    #[test]
    fn check_quality_reports_unknown_analyzers() {
        let temp_dir = TempDir::new().unwrap();
        let result = check_quality(
            temp_dir.path().to_str().unwrap(),
            false,
            Some("missing"),
            false
        );
        assert!(!result.unwrap());
    }

    #[test]
    fn check_quality_supports_verbose_output() {
        let (temp_dir, _file) = dirty_project();
        let verbose = check_quality(temp_dir.path().to_str().unwrap(), true, None, false);
        assert!(verbose.unwrap());
        let clean_dir = TempDir::new().unwrap();
        write_file(clean_dir.path(), "clean.rs", CLEAN_SOURCE);
        let quiet = check_quality(clean_dir.path().to_str().unwrap(), false, None, false);
        assert!(!quiet.unwrap());
    }

    #[test]
    fn check_command_maps_findings_to_the_exit_code() {
        let (temp_dir, _file) = dirty_project();
        let dirty = check_command(
            temp_dir.path().to_str().unwrap(),
            false,
            Some("path_import"),
            false
        );
        assert_eq!(dirty.unwrap(), 1);
        let clean_dir = TempDir::new().unwrap();
        write_file(clean_dir.path(), "clean.rs", CLEAN_SOURCE);
        let clean = check_command(clean_dir.path().to_str().unwrap(), false, None, false);
        assert_eq!(clean.unwrap(), 0);
    }

    #[test]
    fn fix_quality_applies_the_selected_analyzer() {
        let (temp_dir, file) = dirty_project();
        fix_quality(
            temp_dir.path().to_str().unwrap(),
            false,
            Some("path_import")
        )
        .unwrap();
        let content = fs::read_to_string(&file).unwrap();
        assert!(content.contains("use std::fs::read_to_string;"));
        assert!(!content.contains("std::fs::read_to_string(\"f\")"));
    }

    #[test]
    fn fix_quality_reports_unknown_analyzers() {
        let (temp_dir, file) = dirty_project();
        let before = fs::read_to_string(&file).unwrap();
        fix_quality(temp_dir.path().to_str().unwrap(), false, Some("missing")).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
    }

    #[test]
    fn fix_quality_keeps_files_in_dry_run_mode() {
        let (temp_dir, file) = dirty_project();
        let before = fs::read_to_string(&file).unwrap();
        fix_quality(temp_dir.path().to_str().unwrap(), true, None).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
    }

    #[test]
    fn fix_quality_fixes_mod_rs_files() {
        let (temp_dir, mod_rs) = mod_rs_project();
        fix_quality(temp_dir.path().to_str().unwrap(), false, Some("mod_rs")).unwrap();
        assert!(!mod_rs.exists());
        assert!(temp_dir.path().join("helpers.rs").exists());
    }

    #[test]
    fn fix_quality_keeps_mod_rs_files_in_dry_run_mode() {
        let (temp_dir, mod_rs) = mod_rs_project();
        fix_quality(temp_dir.path().to_str().unwrap(), true, Some("mod_rs")).unwrap();
        assert!(mod_rs.exists());
        assert!(!temp_dir.path().join("helpers.rs").exists());
    }

    #[test]
    fn fix_quality_keeps_mod_rs_files_when_the_target_exists() {
        let (temp_dir, mod_rs) = mod_rs_project();
        let target = temp_dir.path().join("helpers.rs");
        fs::write(&target, "KEEP\n").unwrap();
        fix_quality(temp_dir.path().to_str().unwrap(), false, Some("mod_rs")).unwrap();
        assert!(mod_rs.exists());
        assert_eq!(fs::read_to_string(&target).unwrap(), "KEEP\n");
    }

    #[test]
    fn format_quality_applies_all_analyzers() {
        let (temp_dir, file) = dirty_project();
        format_quality(temp_dir.path().to_str().unwrap()).unwrap();
        let content = fs::read_to_string(&file).unwrap();
        assert!(content.contains("use std::fs::read_to_string;"));
        assert!(!content.contains("std::fs::read_to_string(\"f\")"));
    }

    #[test]
    fn run_diff_supports_a_single_analyzer() {
        let (temp_dir, _file) = dirty_project();
        run_diff(
            temp_dir.path().to_str().unwrap(),
            true,
            false,
            Some("path_import"),
            false
        )
        .unwrap();
    }

    #[test]
    fn run_diff_reports_unknown_analyzers() {
        let (temp_dir, file) = dirty_project();
        let before = fs::read_to_string(&file).unwrap();
        run_diff(
            temp_dir.path().to_str().unwrap(),
            false,
            false,
            Some("missing"),
            false
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
    }

    #[test]
    #[cfg(unix)]
    fn run_diff_skips_paths_that_are_not_utf8() {
        use std::os::unix::ffi::OsStringExt;
        let temp_dir = TempDir::new().unwrap();
        let name = std::ffi::OsString::from_vec(vec![b'i', b'n', b'v', 0x80, b'.', b'r', b's']);
        let file = temp_dir.path().join(name);
        fs::write(&file, CLEAN_SOURCE).unwrap();
        run_diff(temp_dir.path().to_str().unwrap(), false, false, None, false).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), CLEAN_SOURCE);
    }

    #[test]
    fn run_split_rejects_directories_without_recursive_mode() {
        let temp_dir = TempDir::new().unwrap();
        write_file(temp_dir.path(), "small.rs", CLEAN_SOURCE);
        let result = run_split(
            temp_dir.path().to_str().unwrap(),
            None,
            None,
            None,
            None,
            None,
            false,
            false,
            None,
            None
        );
        let error = result.unwrap_err();
        assert!(error.to_string().contains("--recursive"));
    }

    #[test]
    fn run_split_previews_a_single_file_without_writing() {
        let temp_dir = TempDir::new().unwrap();
        let file = write_file(temp_dir.path(), "small.rs", CLEAN_SOURCE);
        let before = fs::read_to_string(&file).unwrap();
        run_split(
            file.to_str().unwrap(),
            Some(1),
            None,
            None,
            None,
            None,
            true,
            false,
            None,
            None
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
        assert!(!temp_dir.path().join("small").exists());
    }

    #[test]
    fn run_split_previews_a_directory_without_writing() {
        let temp_dir = TempDir::new().unwrap();
        let file = write_file(temp_dir.path(), "small.rs", CLEAN_SOURCE);
        let before = fs::read_to_string(&file).unwrap();
        run_split(
            temp_dir.path().to_str().unwrap(),
            Some(1),
            None,
            None,
            None,
            None,
            true,
            true,
            None,
            None
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
        assert!(!temp_dir.path().join("small").exists());
    }

    #[test]
    fn run_split_keeps_files_below_the_threshold() {
        let temp_dir = TempDir::new().unwrap();
        let file = write_file(temp_dir.path(), "small.rs", CLEAN_SOURCE);
        let before = fs::read_to_string(&file).unwrap();
        run_split(
            file.to_str().unwrap(),
            None,
            None,
            None,
            None,
            None,
            false,
            false,
            None,
            None
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
        assert!(!temp_dir.path().join("small").exists());
    }

    #[test]
    fn run_split_uses_pure_lines_when_requested() {
        let temp_dir = TempDir::new().unwrap();
        let source = "/// Doc\n/// More\npub fn value() -> i32 {\n    42\n}\n";
        let file = write_file(temp_dir.path(), "documented.rs", source);
        let before = fs::read_to_string(&file).unwrap();
        run_split(
            file.to_str().unwrap(),
            Some(3),
            None,
            None,
            None,
            None,
            false,
            false,
            Some(true),
            None
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
        assert!(!temp_dir.path().join("documented").exists());
    }

    #[test]
    fn run_split_applies_a_split_from_a_config_file() {
        let temp_dir = TempDir::new().unwrap();
        let source = "pub struct Alpha;\npub struct Beta;\npub fn helper() -> i32 {\n    42\n}\n";
        let file = write_file(temp_dir.path(), "large.rs", source);
        let config = write_config(
            temp_dir.path(),
            "max_lines = 2\nformat = false\nverify = false\n"
        );
        run_split(
            file.to_str().unwrap(),
            None,
            None,
            None,
            None,
            None,
            false,
            false,
            None,
            Some(config.to_str().unwrap())
        )
        .unwrap();
        let parent = fs::read_to_string(&file).unwrap();
        assert!(parent.contains("mod "));
        let module_dir = temp_dir.path().join("large");
        assert!(module_dir.is_dir());
        let mut combined = parent;
        for entry in fs::read_dir(&module_dir).unwrap() {
            let entry = entry.unwrap();
            combined.push_str(&fs::read_to_string(entry.path()).unwrap());
        }
        assert!(combined.contains("pub struct Alpha;"));
    }

    #[test]
    fn run_split_honors_dry_run_from_config_file() {
        let temp_dir = TempDir::new().unwrap();
        let source = "pub struct Alpha;\npub struct Beta;\n";
        let file = write_file(temp_dir.path(), "large.rs", source);
        let config = write_config(
            temp_dir.path(),
            "max_lines = 1\ndry_run = true\nformat = false\nverify = false\n"
        );
        run_split(
            file.to_str().unwrap(),
            None,
            None,
            None,
            None,
            None,
            false,
            false,
            None,
            Some(config.to_str().unwrap())
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), source);
        assert!(!temp_dir.path().join("large").exists());
    }

    #[test]
    fn run_split_applies_cli_overrides_over_the_config_file() {
        let temp_dir = TempDir::new().unwrap();
        let source = "pub struct Alpha;\npub struct Beta;\n";
        let file = write_file(temp_dir.path(), "large.rs", source);
        let config = write_config(
            temp_dir.path(),
            "max_lines = 1000\nformat = false\nverify = false\n"
        );
        run_split(
            file.to_str().unwrap(),
            Some(1),
            None,
            Some("one-per-file".to_string()),
            Some(true),
            Some(false),
            false,
            false,
            None,
            Some(config.to_str().unwrap())
        )
        .unwrap();
        assert!(temp_dir.path().join("large").is_dir());
    }

    #[test]
    fn run_split_recursive_applies_a_split_to_a_directory() {
        let temp_dir = TempDir::new().unwrap();
        write_file(
            temp_dir.path(),
            "large.rs",
            "pub struct Alpha;\npub struct Beta;\n"
        );
        let config = write_config(
            temp_dir.path(),
            "max_lines = 1\nformat = false\nverify = false\n"
        );
        run_split(
            temp_dir.path().to_str().unwrap(),
            None,
            None,
            None,
            None,
            None,
            false,
            true,
            None,
            Some(config.to_str().unwrap())
        )
        .unwrap();
        assert!(temp_dir.path().join("large").is_dir());
    }

    #[test]
    fn run_split_rejects_an_invalid_config_file() {
        let temp_dir = TempDir::new().unwrap();
        let file = write_file(temp_dir.path(), "large.rs", "pub struct Alpha;\n");
        let before = fs::read_to_string(&file).unwrap();
        let config = write_config(temp_dir.path(), "strategy = \"bogus\"\n");
        let result = run_split(
            file.to_str().unwrap(),
            None,
            None,
            None,
            None,
            None,
            false,
            false,
            None,
            Some(config.to_str().unwrap())
        );
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
    }

    #[test]
    fn run_split_rejects_a_missing_config_file() {
        let temp_dir = TempDir::new().unwrap();
        let file = write_file(temp_dir.path(), "large.rs", "pub struct Alpha;\n");
        let missing = temp_dir.path().join("missing.toml");
        let result = run_split(
            file.to_str().unwrap(),
            None,
            None,
            None,
            None,
            None,
            false,
            false,
            None,
            Some(missing.to_str().unwrap())
        );
        assert!(result.is_err());
        assert!(!missing.exists());
    }

    #[test]
    fn run_lines_counts_a_single_file() {
        let temp_dir = TempDir::new().unwrap();
        let file = write_file(temp_dir.path(), "sample.rs", CLEAN_SOURCE);
        let result = run_lines(
            file.to_str().unwrap(),
            false,
            false,
            false,
            false,
            false,
            0,
            "path",
            "text"
        );
        assert!(result.is_ok());
    }

    #[test]
    fn run_lines_reports_a_directory_as_json() {
        let temp_dir = TempDir::new().unwrap();
        write_file(temp_dir.path(), "a.rs", CLEAN_SOURCE);
        write_file(temp_dir.path(), "b.rs", CLEAN_SOURCE);
        let result = run_lines(
            temp_dir.path().to_str().unwrap(),
            false,
            false,
            false,
            false,
            false,
            0,
            "total",
            "json"
        );
        assert!(result.is_ok());
    }

    #[test]
    fn run_lines_sorts_by_pure_lines() {
        let temp_dir = TempDir::new().unwrap();
        write_file(temp_dir.path(), "a.rs", CLEAN_SOURCE);
        write_file(temp_dir.path(), "b.rs", DIRTY_SOURCE);
        let result = run_lines(
            temp_dir.path().to_str().unwrap(),
            true,
            true,
            true,
            true,
            true,
            0,
            "pure",
            "text"
        );
        assert!(result.is_ok());
    }

    #[test]
    fn run_lines_filters_files_by_minimum_lines() {
        let temp_dir = TempDir::new().unwrap();
        write_file(temp_dir.path(), "a.rs", CLEAN_SOURCE);
        let result = run_lines(
            temp_dir.path().to_str().unwrap(),
            false,
            false,
            false,
            false,
            false,
            100,
            "path",
            "text"
        );
        assert!(result.is_ok());
    }

    #[test]
    fn run_lines_ignores_non_rust_files() {
        let temp_dir = TempDir::new().unwrap();
        fs::write(temp_dir.path().join("notes.txt"), "text\n").unwrap();
        let result = run_lines(
            temp_dir.path().to_str().unwrap(),
            false,
            false,
            false,
            false,
            false,
            0,
            "path",
            "text"
        );
        assert!(result.is_ok());
    }

    #[test]
    fn run_lines_handles_an_empty_directory() {
        let temp_dir = TempDir::new().unwrap();
        let result = run_lines(
            temp_dir.path().to_str().unwrap(),
            false,
            false,
            false,
            false,
            false,
            0,
            "path",
            "json"
        );
        assert!(result.is_ok());
    }

    #[test]
    fn run_lines_rejects_files_that_are_not_valid_rust() {
        let temp_dir = TempDir::new().unwrap();
        write_file(temp_dir.path(), "bad.rs", "fn main( {\n");
        let result = run_lines(
            temp_dir.path().to_str().unwrap(),
            false,
            false,
            false,
            false,
            false,
            0,
            "path",
            "text"
        );
        assert!(result.is_err());
    }
}
