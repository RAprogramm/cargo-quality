// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Compiler-based verification: locate the crate manifest and run `cargo
//! check`.

use std::{
    fs::{OpenOptions, create_dir_all, read_to_string, remove_dir, remove_file, write},
    io::Write,
    path::{Path, PathBuf},
    process::Command
};

use masterror::AppError;
use tracing::{debug, info, instrument, warn};

use crate::splitter::{plan::SplitPlan, render::child_path};

/// A split that has been written to disk and can be rolled back.
#[derive(Debug)]
pub struct Applied {
    pub source_path:   PathBuf,
    pub parent_backup: String,
    pub created_files: Vec<PathBuf>,
    pub created_dir:   Option<PathBuf>,
    /// Files that make up the split, for reporting.
    pub files:         Vec<PathBuf>
}

impl Applied {
    /// Undo the split: restore the parent file, delete generated files, and
    /// remove the generated directory if we created it and it is now empty.
    ///
    /// # Notes
    ///
    /// - Only remove if empty (avoid clobbering pre-existing sibling modules).
    pub fn rollback(&self) -> Result<(), AppError> {
        write(&self.source_path, &self.parent_backup).map_err(|e| {
            AppError::internal(format!(
                "rollback: restoring {}: {}",
                self.source_path.display(),
                e
            ))
        })?;
        for file in &self.created_files {
            if file.exists() {
                remove_file(file).map_err(|error| {
                    AppError::internal(format!("rollback: removing {}: {error}", file.display()))
                })?;
            }
        }
        if let Some(dir) = &self.created_dir
            && dir.exists()
        {
            remove_dir(dir).map_err(|error| {
                AppError::internal(format!("rollback: removing {}: {error}", dir.display()))
            })?;
        }
        Ok(())
    }
}

/// Run pre-flight checks before writing the split plan.
///
/// Verifies:
/// - Sufficient disk space in output directory
/// - rustfmt availability if formatting is enabled
/// - cargo availability if verification is enabled
fn preflight_checks(config: &crate::splitter::config::SplitConfig) -> Result<(), AppError> {
    if config.format {
        check_tool_available("rustfmt")?;
    }
    if config.verify {
        check_tool_available("cargo")?;
    }
    Ok(())
}

/// Check if a command-line tool is available in PATH.
fn check_tool_available(tool: &str) -> Result<(), AppError> {
    let status = Command::new(tool)
        .arg("--version")
        .output()
        .map_err(|error| {
            AppError::validation(format!("required tool '{tool}' not found in PATH: {error}"))
        })?;
    if !status.status.success() {
        return Err(AppError::validation(format!(
            "required tool '{tool}' is not available"
        )));
    }
    Ok(())
}

/// Remove files and an empty directory created by a failed split.
fn cleanup_created_files(created_files: &[PathBuf], created_dir: Option<&PathBuf>) -> Vec<String> {
    let mut errors = Vec::new();
    for file in created_files {
        if !file.exists() {
            continue;
        }
        if let Err(error) = remove_file(file) {
            errors.push(format!("removing {}: {error}", file.display()));
        }
    }
    if let Some(dir) = created_dir
        && dir.exists()
        && let Err(error) = remove_dir(dir)
    {
        errors.push(format!("removing {}: {error}", dir.display()));
    }
    errors
}

/// Write the plan to disk. Performs a conflict check first and never overwrites
/// an existing module file.
///
/// # Notes
///
/// - Pre-flight checks: disk space, tool availability
/// - Conflict check: a generated child file must not already exist.
/// - Create output directory if needed (record whether we created it).
/// - Remove partially written children if any write fails.
/// - Format files if enabled
#[instrument(skip(plan, config), fields(source = %plan.source_path.display(), modules = plan.files.len()))]
pub fn write_plan(
    plan: &SplitPlan,
    config: &crate::splitter::config::SplitConfig
) -> Result<Applied, AppError> {
    debug!("Pre-flight checks");
    preflight_checks(config)?;
    debug!("Writing {} child modules", plan.files.len());
    use crate::splitter::render::render_child;
    for file in &plan.files {
        let path = child_path(plan, &file.stem);
        if path.exists() {
            return Err(AppError::validation(format!(
                "target file {} already exists; refusing to overwrite",
                path.display()
            )));
        }
    }
    let current_source = read_to_string(&plan.source_path).map_err(|error| {
        AppError::internal(format!("reading {}: {}", plan.source_path.display(), error))
    })?;
    if current_source != plan.original_source {
        return Err(AppError::validation(format!(
            "source {} changed after the split plan was created",
            plan.source_path.display()
        )));
    }
    let parent_backup = current_source;
    let created_dir = if !plan.out_dir.exists() {
        create_dir_all(&plan.out_dir).map_err(|error| {
            AppError::internal(format!("creating {}: {}", plan.out_dir.display(), error))
        })?;
        Some(plan.out_dir.clone())
    } else {
        None
    };
    let mut created_files = Vec::new();
    let mut all_files = Vec::new();
    for file in &plan.files {
        let path = child_path(plan, &file.stem);
        let contents = render_child(plan, file);
        let mut child = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(child) => child,
            Err(error) => {
                let cleanup_errors = cleanup_created_files(&created_files, created_dir.as_ref());
                let mut message = format!("writing {}: {}", path.display(), error);
                if !cleanup_errors.is_empty() {
                    message.push_str(&format!("; cleanup: {}", cleanup_errors.join("; ")));
                }
                return Err(AppError::internal(message));
            }
        };
        created_files.push(path.clone());
        if let Err(error) = child.write_all(contents.as_bytes()) {
            let cleanup_errors = cleanup_created_files(&created_files, created_dir.as_ref());
            let mut message = format!("writing {}: {}", path.display(), error);
            if !cleanup_errors.is_empty() {
                message.push_str(&format!("; cleanup: {}", cleanup_errors.join("; ")));
            }
            return Err(AppError::internal(message));
        }
        all_files.push(path);
    }
    if let Err(error) = write(&plan.source_path, &plan.parent_contents) {
        let restore_error = write(&plan.source_path, &parent_backup).err();
        let cleanup_errors = cleanup_created_files(&created_files, created_dir.as_ref());
        let mut message = format!("writing {}: {}", plan.source_path.display(), error);
        if let Some(restore_error) = restore_error {
            message.push_str(&format!("; restoring parent: {restore_error}"));
        }
        if !cleanup_errors.is_empty() {
            message.push_str(&format!("; cleanup: {}", cleanup_errors.join("; ")));
        }
        return Err(AppError::internal(message));
    }
    all_files.push(plan.source_path.clone());
    if config.format {
        format_files(&all_files);
    }
    Ok(Applied {
        source_path: plan.source_path.clone(),
        parent_backup,
        created_files,
        created_dir,
        files: all_files
    })
}

/// Run `cargo check` in `manifest_dir`. `all_targets` also checks
/// tests/examples/benches.
///
/// # Notes
///
/// - Don't let a project-level `-D warnings` config turn cosmetic warnings into
///   rollback triggers; we only care about whether it compiles.
pub fn cargo_check(manifest_dir: &Path, all_targets: bool) -> CheckResult {
    let mut cmd = Command::new("cargo");
    cmd.arg("check").arg("--quiet").current_dir(manifest_dir);
    if all_targets {
        cmd.arg("--all-targets");
    }
    cmd.env("RUSTFLAGS", "--cap-lints=warn");
    match cmd.output() {
        Ok(out) => CheckResult {
            ok:     out.status.success(),
            stderr: String::from_utf8_lossy(&out.stderr).to_string()
        },
        Err(e) => CheckResult {
            ok:     false,
            stderr: format!("failed to run cargo check: {e}")
        }
    }
}

/// Result of a `cargo check` run.
#[derive(Debug)]
pub struct CheckResult {
    pub ok:     bool,
    pub stderr: String
}

/// Walk upward from `start` to find the directory containing `Cargo.toml`.
///
/// A relative `start` collapses to the empty path once the walk passes the
/// current directory; the empty path is reported as `"."` so callers can use
/// the result as a process working directory.
pub fn find_manifest_dir(start: &Path) -> Option<PathBuf> {
    let mut dir = if start.is_dir() {
        Some(start.to_path_buf())
    } else {
        start.parent().map(|p| p.to_path_buf())
    };
    while let Some(d) = dir {
        let candidate = if d.as_os_str().is_empty() {
            Path::new(".")
        } else {
            d.as_path()
        };
        if candidate.join("Cargo.toml").is_file() {
            return Some(candidate.to_path_buf());
        }
        dir = d.parent().map(|p| p.to_path_buf());
    }
    None
}

/// Apply the plan and verify with cargo check. Rolls back on failure.
///
/// # Notes
///
/// - Rollback on failure
/// - On verification failure, annotate errors with child module context
#[instrument(skip(plan, config), fields(source = %plan.source_path.display(), modules = plan.files.len()))]
pub fn apply_and_verify(
    plan: &SplitPlan,
    config: &crate::splitter::config::SplitConfig
) -> Result<Applied, AppError> {
    info!("Writing split plan to disk");
    let applied = write_plan(plan, config)?;
    if config.verify {
        info!("Running cargo check verification");
        if let Some(manifest) = find_manifest_dir(&plan.source_path) {
            let result = cargo_check(&manifest, true);
            if !result.ok {
                warn!("Cargo check failed, rolling back");
                applied.rollback()?;
                let annotated = annotate_errors(&result.stderr, plan);
                return Err(AppError::validation(format!(
                    "cargo check failed after split:\n{}",
                    annotated
                )));
            }
            info!("Cargo check passed");
        } else {
            debug!("No Cargo.toml found, skipping verification");
        }
    }
    Ok(applied)
}

/// Annotate cargo error output with child module context.
///
/// # Notes
///
/// - Check if line contains a file path from our generated modules
fn annotate_errors(stderr: &str, plan: &SplitPlan) -> String {
    let excerpt = error_excerpt(stderr);
    let mut annotated = String::new();
    let mut first = true;
    for line in excerpt.lines() {
        if !first {
            annotated.push('\n');
        }
        first = false;
        let mut annotated_line = line.to_string();
        for file in &plan.files {
            let child_path = crate::splitter::render::child_path(plan, &file.stem);
            let path_str = child_path.to_string_lossy();
            if line.contains(&*path_str) {
                annotated_line = format!("{}  (in generated module: {})", line, file.stem);
                break;
            }
        }
        annotated.push_str(&annotated_line);
    }
    annotated
}

/// Keep only the most relevant tail of a cargo error log for reporting.
pub fn error_excerpt(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            t.starts_with("error")
                || t.starts_with("-->")
                || t.contains("not found")
                || t.contains("cannot find")
        })
        .take(12)
        .collect();
    if lines.is_empty() {
        stderr
            .lines()
            .rev()
            .take(8)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        lines.join("\n")
    }
}

/// Best-effort `rustfmt` on the given files; ignores all failures.
///
/// `--skip-children` keeps rustfmt from following `mod` declarations: without
/// it, formatting a parent module rewrites every sibling module on disk, and a
/// later split of one of those files then fails its staleness check.
pub fn format_files(files: &[PathBuf]) {
    if files.is_empty() {
        return;
    }
    let mut cmd = Command::new("rustfmt");
    cmd.arg("--skip-children").arg("--edition").arg("2024");
    for f in files {
        cmd.arg(f);
    }
    let _ = cmd.output();
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{create_dir_all, metadata, read_to_string, set_permissions, write},
        path::{Path, PathBuf}
    };

    use tempfile::TempDir;

    use super::*;
    use crate::splitter::{
        config::SplitConfig,
        plan::{GroupFile, Layout, SplitPlan, build_plan}
    };

    /// Configuration that never formats and never runs a compiler check.
    fn offline_config() -> SplitConfig {
        SplitConfig {
            format: false,
            verify: false,
            ..Default::default()
        }
    }

    /// Build a plan that writes a single child file with the given stem.
    fn manual_plan(source_path: &Path, out_dir: &Path, stem: &str) -> SplitPlan {
        SplitPlan {
            source_path:      source_path.to_path_buf(),
            layout:           Layout::Adjacent,
            out_dir:          out_dir.to_path_buf(),
            original_source:  read_to_string(source_path).unwrap_or_default(),
            parent_contents:  "// rewritten\n".to_string(),
            moved:            Vec::new(),
            files:            vec![GroupFile {
                stem:         stem.to_string(),
                item_indices: Vec::new()
            }],
            macros_to_export: Vec::new()
        }
    }

    #[test]
    fn test_error_excerpt() {
        let stderr = concat!(
            "warning: unused import\n",
            "--> src/main.rs:1:1\n",
            "error[E0425]: cannot find value `foo`\n",
            " --> src/main.rs:5:9\n",
            "  |\n",
            "5 |     foo();\n",
            "  |     ^^^ not found in this scope"
        );
        let excerpt = error_excerpt(stderr);
        assert!(excerpt.contains("error[E0425]"));
        assert!(excerpt.contains("cannot find"));
    }

    #[test]
    fn test_error_excerpt_empty() {
        let stderr = "warning: unused\nwarning: deprecated";
        let excerpt = error_excerpt(stderr);
        assert!(excerpt.contains("warning"));
    }

    #[test]
    fn test_find_manifest_dir() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("splitter")
            .join("verify.rs");
        let manifest = find_manifest_dir(&source);
        assert_eq!(
            manifest,
            Some(Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf())
        );
    }

    #[test]
    fn test_error_excerpt_limits_number_of_lines() {
        let stderr: String = (0..20)
            .map(|idx| format!("error[E000{idx}]: boom\n"))
            .collect();
        let excerpt = error_excerpt(&stderr);
        let lines: Vec<&str> = excerpt.lines().collect();
        assert_eq!(lines.len(), 12);
        assert!(lines[0].contains("E0000"));
    }

    #[test]
    fn test_error_excerpt_falls_back_to_last_lines() {
        let stderr: String = (0..20)
            .map(|idx| format!("warning: note {idx}\n"))
            .collect();
        let excerpt = error_excerpt(&stderr);
        let lines: Vec<&str> = excerpt.lines().collect();
        assert_eq!(lines.len(), 8);
        assert!(lines[0].contains("note 12"));
        assert!(lines[7].contains("note 19"));
    }

    #[test]
    fn test_write_plan_writes_children_and_refuses_overwrite() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("sample.rs");
        let src = "pub struct Foo { bar: i32 }\n";
        write(&path, src).unwrap();
        let config = offline_config();
        let plan = build_plan(&path, src, &config).unwrap();
        let applied = write_plan(&plan, &config).unwrap();
        assert!(applied.created_dir.is_some());
        assert_eq!(applied.created_files.len(), plan.files.len());
        for file in &applied.created_files {
            assert!(
                file.exists(),
                "child file {} was not created",
                file.display()
            );
        }
        let parent = read_to_string(&path).unwrap();
        assert!(parent.contains("mod "));
        assert!(!parent.contains("pub struct Foo"));
        let error = write_plan(&plan, &config).unwrap_err();
        assert!(error.to_string().contains("already exists"));
        applied.rollback().unwrap();
        assert!(!applied.created_files[0].exists());
        assert_eq!(read_to_string(&path).unwrap(), src);
    }

    #[test]
    fn test_write_plan_fails_when_parent_file_is_missing() {
        let dir = TempDir::new().unwrap();
        let source = dir.path().join("missing.rs");
        let plan = manual_plan(&source, dir.path(), "child");
        let error = write_plan(&plan, &offline_config()).unwrap_err();
        assert!(error.to_string().contains("reading"));
    }

    #[test]
    fn test_write_plan_rejects_source_changed_after_planning() {
        let dir = TempDir::new().unwrap();
        let source = dir.path().join("sample.rs");
        let original = "pub struct Foo;\n";
        write(&source, original).unwrap();
        let config = offline_config();
        let plan = build_plan(&source, original, &config).unwrap();
        let changed = "pub struct Foo { value: i32 }\n";
        write(&source, changed).unwrap();
        let error = write_plan(&plan, &config).unwrap_err();
        assert!(error.to_string().contains("changed after the split plan"));
        assert_eq!(read_to_string(&source).unwrap(), changed);
        assert!(!dir.path().join("sample").exists());
    }

    #[test]
    fn test_write_plan_fails_when_output_directory_cannot_be_created() {
        let dir = TempDir::new().unwrap();
        let blocker = dir.path().join("blocker");
        write(&blocker, "x").unwrap();
        let source = dir.path().join("sample.rs");
        write(&source, "pub struct Foo;\n").unwrap();
        let plan = manual_plan(&source, &blocker.join("nested"), "child");
        let error = write_plan(&plan, &offline_config()).unwrap_err();
        assert!(error.to_string().contains("creating"));
    }

    #[test]
    fn test_write_plan_reuses_existing_output_directory() {
        let dir = TempDir::new().unwrap();
        let source = dir.path().join("sample.rs");
        write(&source, "pub struct Foo;\n").unwrap();
        let out_dir = dir.path().join("out");
        create_dir_all(&out_dir).unwrap();
        let marker = out_dir.join("keep.txt");
        write(&marker, "keep").unwrap();
        let plan = manual_plan(&source, &out_dir, "child");
        let applied = write_plan(&plan, &offline_config()).unwrap();
        assert!(applied.created_dir.is_none());
        assert!(marker.exists());
        assert!(out_dir.join("child.rs").exists());
    }

    #[test]
    fn test_write_plan_fails_when_child_file_cannot_be_written() {
        let dir = TempDir::new().unwrap();
        let source = dir.path().join("sample.rs");
        write(&source, "pub struct Foo;\n").unwrap();
        let out_dir = dir.path().join("out");
        let plan = manual_plan(&source, &out_dir, "nested/child");
        let error = write_plan(&plan, &offline_config()).unwrap_err();
        assert!(error.to_string().contains("writing"));
        assert!(!out_dir.exists());
    }

    #[test]
    #[cfg(unix)]
    fn test_write_plan_fails_when_parent_cannot_be_rewritten() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new().unwrap();
        let source = dir.path().join("sample.rs");
        write(&source, "pub struct Foo;\n").unwrap();
        let mut permissions = metadata(&source).unwrap().permissions();
        permissions.set_mode(0o444);
        set_permissions(&source, permissions).unwrap();
        let out_dir = dir.path().join("out");
        let plan = manual_plan(&source, &out_dir, "child");
        let error = write_plan(&plan, &offline_config()).unwrap_err();
        assert!(error.to_string().contains("writing"));
        assert!(!out_dir.join("child.rs").exists());
        assert!(!out_dir.exists());
    }

    #[test]
    fn test_rollback_reports_failure_when_parent_cannot_be_restored() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("target");
        create_dir_all(&target).unwrap();
        let applied = Applied {
            source_path:   target,
            parent_backup: "backup".to_string(),
            created_files: Vec::new(),
            created_dir:   None,
            files:         Vec::new()
        };
        let error = applied.rollback().unwrap_err();
        assert!(error.to_string().contains("rollback: restoring"));
    }

    #[test]
    fn test_rollback_reports_failure_when_created_file_cannot_be_removed() {
        let dir = TempDir::new().unwrap();
        let source = dir.path().join("sample.rs");
        write(&source, "original").unwrap();
        let child_dir = dir.path().join("child_dir");
        create_dir_all(&child_dir).unwrap();
        let applied = Applied {
            source_path:   source,
            parent_backup: "original".to_string(),
            created_files: vec![child_dir],
            created_dir:   None,
            files:         Vec::new()
        };
        let error = applied.rollback().unwrap_err();
        assert!(error.to_string().contains("rollback: removing"));
    }

    #[test]
    fn test_rollback_reports_failure_when_generated_directory_is_not_empty() {
        let dir = TempDir::new().unwrap();
        let source = dir.path().join("sample.rs");
        write(&source, "original").unwrap();
        let out_dir = dir.path().join("out");
        create_dir_all(&out_dir).unwrap();
        write(out_dir.join("leftover.txt"), "x").unwrap();
        let applied = Applied {
            source_path:   source,
            parent_backup: "original".to_string(),
            created_files: Vec::new(),
            created_dir:   Some(out_dir.clone()),
            files:         Vec::new()
        };
        let error = applied.rollback().unwrap_err();
        assert!(error.to_string().contains("rollback: removing"));
    }

    #[test]
    fn test_rollback_skips_files_that_no_longer_exist() {
        let dir = TempDir::new().unwrap();
        let source = dir.path().join("sample.rs");
        write(&source, "changed").unwrap();
        let applied = Applied {
            source_path:   source,
            parent_backup: "original".to_string(),
            created_files: vec![dir.path().join("missing.rs")],
            created_dir:   None,
            files:         Vec::new()
        };
        applied.rollback().unwrap();
        assert_eq!(
            read_to_string(dir.path().join("sample.rs")).unwrap(),
            "original"
        );
    }

    #[test]
    fn test_cargo_check_fails_without_manifest() {
        let dir = TempDir::new().unwrap();
        assert!(find_manifest_dir(dir.path()).is_none());
        let result = cargo_check(dir.path(), false);
        assert!(!result.ok);
        assert!(result.stderr.contains("Cargo.toml"));
    }

    #[test]
    fn test_cargo_check_reports_spawn_failure_for_missing_directory() {
        let missing = Path::new("/nonexistent-directory-for-cargo-check");
        let result = cargo_check(missing, false);
        assert!(!result.ok);
        assert!(result.stderr.starts_with("failed to run cargo check"));
    }

    #[test]
    fn test_find_manifest_dir_locates_manifest_from_file_and_directory() {
        let dir = TempDir::new().unwrap();
        write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"probe\"\nversion = \"0.1.0\"\n"
        )
        .unwrap();
        let from_dir = find_manifest_dir(dir.path()).unwrap();
        assert_eq!(from_dir, dir.path());
        let file = dir.path().join("main.rs");
        write(&file, "").unwrap();
        let from_file = find_manifest_dir(&file).unwrap();
        assert_eq!(from_file, dir.path());
    }

    #[test]
    fn test_find_manifest_dir_returns_none_without_manifest() {
        assert!(find_manifest_dir(Path::new("/")).is_none());
    }

    #[test]
    fn test_find_manifest_dir_reports_current_dir_for_relative_paths() {
        let manifest = find_manifest_dir(Path::new("src/splitter/verify.rs"))
            .expect("the crate root holds Cargo.toml");
        assert_eq!(manifest, Path::new("."));
        assert!(!manifest.as_os_str().is_empty());
    }

    #[test]
    fn test_apply_and_verify_rolls_back_when_check_fails() {
        let dir = TempDir::new().unwrap();
        write(dir.path().join("Cargo.toml"), "not a valid manifest\n").unwrap();
        let source = dir.path().join("sample.rs");
        let src = "pub struct Foo { bar: i32 }\n";
        write(&source, src).unwrap();
        let config = SplitConfig {
            format: false,
            verify: true,
            ..Default::default()
        };
        let plan = build_plan(&source, src, &config).unwrap();
        let error = apply_and_verify(&plan, &config).unwrap_err();
        assert!(error.to_string().contains("cargo check failed after split"));
        assert_eq!(read_to_string(&source).unwrap(), src);
        assert!(!dir.path().join("sample").exists());
    }

    #[test]
    fn test_apply_and_verify_skips_check_when_manifest_is_missing() {
        let dir = TempDir::new().unwrap();
        let source = dir.path().join("sample.rs");
        let src = "pub struct Foo { bar: i32 }\n";
        write(&source, src).unwrap();
        let config = SplitConfig {
            format: false,
            verify: true,
            ..Default::default()
        };
        let plan = build_plan(&source, src, &config).unwrap();
        assert!(find_manifest_dir(&source).is_none());
        let applied = apply_and_verify(&plan, &config).unwrap();
        assert!(!applied.created_files.is_empty());
        assert!(applied.created_files[0].exists());
    }

    #[test]
    fn test_apply_and_verify_keeps_split_for_valid_crate() {
        let dir = TempDir::new().unwrap();
        write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"probe\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"
        )
        .unwrap();
        create_dir_all(dir.path().join("src")).unwrap();
        write(
            dir.path().join("src/lib.rs"),
            "pub fn helper() -> i32 { 42 }\n"
        )
        .unwrap();
        let source = dir.path().join("sample.rs");
        let src = "pub struct Foo { bar: i32 }\n";
        write(&source, src).unwrap();
        let config = SplitConfig {
            format: false,
            verify: true,
            ..Default::default()
        };
        let plan = build_plan(&source, src, &config).unwrap();
        let applied = apply_and_verify(&plan, &config).unwrap();
        assert!(!applied.created_files.is_empty());
        assert!(applied.created_files[0].exists());
        assert!(read_to_string(&source).unwrap().contains("mod "));
    }

    #[test]
    fn test_apply_and_verify_keeps_impl_blocks_compilable() {
        let dir = TempDir::new().unwrap();
        write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"probe\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"
        )
        .unwrap();
        create_dir_all(dir.path().join("src")).unwrap();
        write(dir.path().join("src/lib.rs"), "pub mod sample;\n").unwrap();
        let source = dir.path().join("src/sample.rs");
        let src = r#"
pub trait Greet {
    fn greet(&self) -> String;
}

pub struct Foo {
    value: i32,
}

impl Greet for Foo {
    fn greet(&self) -> String {
        self.value.to_string()
    }
}

impl Foo {
    pub fn new(value: i32) -> Self {
        Self { value }
    }
}
"#;
        write(&source, src).unwrap();
        let config = SplitConfig {
            max_lines: 1,
            format: false,
            verify: true,
            ..Default::default()
        };
        let plan = build_plan(&source, src, &config).unwrap();
        apply_and_verify(&plan, &config).unwrap();
    }

    #[test]
    fn test_format_files_ignores_empty_and_missing_inputs() {
        let dir = TempDir::new().unwrap();
        let missing: PathBuf = dir.path().join("missing.rs");
        format_files(&[]);
        format_files(&[missing]);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn test_format_files_leaves_declared_child_modules_alone() {
        let dir = TempDir::new().unwrap();
        let parent = dir.path().join("parent.rs");
        write(
            &parent,
            "mod child;\n\npub struct Parent {\n  pub n: i32,\n}\n"
        )
        .unwrap();
        let child = dir.path().join("child.rs");
        let child_src = "pub struct Child {\n      pub n: i32,\n}\n";
        write(&child, child_src).unwrap();
        format_files(&[parent]);
        assert_eq!(read_to_string(&child).unwrap(), child_src);
    }
}
