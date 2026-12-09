// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Compiler-based verification: locate the crate manifest and run `cargo
//! check`.

use std::{
    path::{Path, PathBuf},
    process::Command
};

use masterror::AppError;

use crate::{
    error::IoError,
    splitter::{plan::SplitPlan, render::child_path}
};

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
    pub fn rollback(&self) -> Result<(), AppError> {
        std::fs::write(&self.source_path, &self.parent_backup).map_err(|e| {
            AppError::internal(format!(
                "rollback: restoring {}: {}",
                self.source_path.display(),
                e
            ))
        })?;
        for f in &self.created_files {
            let _ = std::fs::remove_file(f);
        }
        if let Some(dir) = &self.created_dir {
            // Only remove if empty (avoid clobbering pre-existing sibling
            // modules).
            let _ = std::fs::remove_dir(dir);
        }
        Ok(())
    }
}

/// Write the plan to disk. Performs a conflict check first and never overwrites
/// an existing module file.
pub fn write_plan(
    plan: &SplitPlan,
    config: &crate::splitter::config::SplitConfig
) -> Result<Applied, AppError> {
    use crate::splitter::render::render_child;

    // Conflict check: a generated child file must not already exist.
    for file in &plan.files {
        let path = child_path(plan, &file.stem);
        if path.exists() {
            return Err(AppError::validation(format!(
                "target file {} already exists; refusing to overwrite",
                path.display()
            )));
        }
    }

    let parent_backup = std::fs::read_to_string(&plan.source_path).map_err(|e| {
        AppError::internal(format!("reading {}: {}", plan.source_path.display(), e))
    })?;

    // Create output directory if needed (record whether we created it).
    let created_dir = if !plan.out_dir.exists() {
        std::fs::create_dir_all(&plan.out_dir).map_err(|e| {
            AppError::internal(format!("creating {}: {}", plan.out_dir.display(), e))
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
        std::fs::write(&path, contents)
            .map_err(|e| AppError::internal(format!("writing {}: {}", path.display(), e)))?;
        created_files.push(path.clone());
        all_files.push(path);
    }

    std::fs::write(&plan.source_path, &plan.parent_contents).map_err(|e| {
        AppError::internal(format!("writing {}: {}", plan.source_path.display(), e))
    })?;
    all_files.push(plan.source_path.clone());

    // Format files if enabled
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
pub fn cargo_check(manifest_dir: &Path, all_targets: bool) -> CheckResult {
    let mut cmd = Command::new("cargo");
    cmd.arg("check").arg("--quiet").current_dir(manifest_dir);
    if all_targets {
        cmd.arg("--all-targets");
    }
    // Don't let a project-level `-D warnings` config turn cosmetic warnings
    // into rollback triggers; we only care about whether it compiles.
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
pub fn find_manifest_dir(start: &Path) -> Option<PathBuf> {
    let mut dir = if start.is_dir() {
        Some(start.to_path_buf())
    } else {
        start.parent().map(|p| p.to_path_buf())
    };
    while let Some(d) = dir {
        if d.join("Cargo.toml").is_file() {
            return Some(d);
        }
        dir = d.parent().map(|p| p.to_path_buf());
    }
    None
}

/// Apply the plan and verify with cargo check. Rolls back on failure.
pub fn apply_and_verify(
    plan: &SplitPlan,
    config: &crate::splitter::config::SplitConfig
) -> Result<Applied, AppError> {
    let applied = write_plan(plan, config)?;

    if config.verify {
        if let Some(manifest) = find_manifest_dir(&plan.source_path) {
            let result = cargo_check(&manifest, true);
            if !result.ok {
                // Rollback on failure
                applied.rollback()?;
                return Err(AppError::validation(format!(
                    "cargo check failed after split:\n{}",
                    error_excerpt(&result.stderr)
                )));
            }
        }
    }

    Ok(applied)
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
pub fn format_files(files: &[PathBuf]) {
    if files.is_empty() {
        return;
    }
    let mut cmd = Command::new("rustfmt");
    cmd.arg("--edition").arg("2024");
    for f in files {
        cmd.arg(f);
    }
    let _ = cmd.output();
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn test_error_excerpt() {
        let stderr = "warning: unused import\n--> src/main.rs:1:1\nerror[E0425]: cannot find value `foo`\n --> src/main.rs:5:9\n  |\n5 |     foo();\n  |     ^^^ not found in this scope";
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
        let manifest = find_manifest_dir(Path::new(
            "/home/ra/Projects/open-source/cargo-quality/src/splitter/verify.rs"
        ));
        assert!(manifest.is_some());
        assert!(manifest.unwrap().join("Cargo.toml").exists());
    }
}
