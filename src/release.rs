// SPDX-FileCopyrightText: 2025 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Release cutting support: version bump, local quality gates, commit and
//! push. The heavy lifting (changelog, tag, GitHub Release, crates.io
//! publish) stays in CI, triggered by the bump commit on `main`.

use std::{fs, path::Path, process::Command};

use cargo_quality::error::IoError;
use masterror::{AppError, AppResult};

/// A semantic version triple.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    /// Major component.
    pub major: u64,
    /// Minor component.
    pub minor: u64,
    /// Patch component.
    pub patch: u64
}

impl Version {
    /// Parses a `major.minor.patch` string.
    ///
    /// # Arguments
    ///
    /// * `text` - Candidate version string
    ///
    /// # Returns
    ///
    /// `Some(Version)` when the string is exactly three numeric components
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Version {
            major,
            minor,
            patch
        })
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{major}.{minor}.{patch}",
            major = self.major,
            minor = self.minor,
            patch = self.patch
        )
    }
}

/// Bumps a version by kind or replaces it with an explicit version.
///
/// # Arguments
///
/// * `current` - Version currently declared in the manifest
/// * `kind` - `patch`, `minor`, `major`, or an explicit `X.Y.Z`
///
/// # Returns
///
/// The next version, or a validation error for unknown bump kinds
pub fn bump_version(current: &Version, kind: &str) -> AppResult<Version> {
    match kind {
        "patch" => Ok(Version {
            patch: current.patch + 1,
            ..current.clone()
        }),
        "minor" => Ok(Version {
            minor: current.minor + 1,
            patch: 0,
            ..current.clone()
        }),
        "major" => Ok(Version {
            major: current.major + 1,
            minor: 0,
            patch: 0
        }),
        other => Version::parse(other).ok_or_else(|| {
            AppError::validation(format!(
                "Unknown bump '{other}': use patch, minor, major, or an explicit X.Y.Z version"
            ))
        })
    }
}

/// Reads the package version from a Cargo manifest.
///
/// # Arguments
///
/// * `manifest` - Path to Cargo.toml
///
/// # Returns
///
/// The first `version = "X.Y.Z"` entry found in the manifest
pub fn read_version(manifest: &Path) -> AppResult<Version> {
    let content = fs::read_to_string(manifest).map_err(|e| AppError::from(IoError::from(e)))?;
    let key = "version = \"";
    let start = content
        .find(key)
        .ok_or_else(|| AppError::validation("No version entry found in Cargo.toml"))?;
    let value_start = start + key.len();
    let end = content[value_start..]
        .find('"')
        .ok_or_else(|| AppError::validation("Malformed version entry in Cargo.toml"))?
        + value_start;
    Version::parse(&content[value_start..end])
        .ok_or_else(|| AppError::validation("Version in Cargo.toml is not X.Y.Z"))
}

/// Writes a new package version into a Cargo manifest, preserving the rest.
///
/// # Arguments
///
/// * `manifest` - Path to Cargo.toml
/// * `version` - New package version
///
/// # Returns
///
/// `AppResult<()>` - Ok when the manifest was rewritten
pub fn write_version(manifest: &Path, version: &Version) -> AppResult<()> {
    let content = fs::read_to_string(manifest).map_err(|e| AppError::from(IoError::from(e)))?;
    let key = "version = \"";
    let start = content
        .find(key)
        .ok_or_else(|| AppError::validation("No version entry found in Cargo.toml"))?;
    let value_start = start + key.len();
    let end = content[value_start..]
        .find('"')
        .ok_or_else(|| AppError::validation("Malformed version entry in Cargo.toml"))?
        + value_start;
    let updated = format!("{}{version}{}", &content[..value_start], &content[end..]);
    fs::write(manifest, updated).map_err(|e| AppError::from(IoError::from(e)))?;
    Ok(())
}

/// Runs a git command in the current directory.
///
/// # Arguments
///
/// * `args` - Git arguments, without the leading `git`
///
/// # Returns
///
/// Trimmed stdout on success, or an internal error carrying git's stderr
fn git(args: &[&str]) -> AppResult<String> {
    let output = Command::new("git")
        .args(args)
        .output()
        .map_err(|e| AppError::internal(format!("git {} failed to start: {e}", args.join(" "))))?;
    if !output.status.success() {
        return Err(AppError::internal(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Outcome of a single local quality gate.
struct Gate {
    /// Human-readable gate name.
    name:   &'static str,
    /// Whether the gate passed.
    passed: bool,
    /// Failure detail, empty when passed.
    detail: String
}

/// Runs one quality gate with inherited stdio.
fn run_gate(name: &'static str, program: &str, args: &[&str], envs: &[(&str, &str)]) -> Gate {
    println!("  -> {name}");
    let mut command = Command::new(program);
    command.args(args);
    for (key, value) in envs {
        command.env(key, value);
    }
    match command.status() {
        Ok(status) if status.success() => Gate {
            name,
            passed: true,
            detail: String::new()
        },
        Ok(status) => Gate {
            name,
            passed: false,
            detail: format!("exit status {status}")
        },
        Err(e) => Gate {
            name,
            passed: false,
            detail: e.to_string()
        }
    }
}

/// Whether an optional tool is available on PATH.
fn tool_available(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
}

/// Runs the local quality gates that protect the release.
///
/// # Returns
///
/// Outcomes for every gate that ran, in execution order
fn run_gates() -> Vec<Gate> {
    let mut gates = vec![
        run_gate(
            "format (cargo +nightly fmt)",
            "cargo",
            &["+nightly", "fmt", "--all", "--", "--check"],
            &[]
        ),
        run_gate(
            "clippy (deny warnings)",
            "cargo",
            &[
                "clippy",
                "--all-targets",
                "--all-features",
                "--",
                "-D",
                "warnings"
            ],
            &[]
        ),
        run_gate("tests", "cargo", &["test", "--all-features"], &[]),
        run_gate(
            "docs (deny warnings)",
            "cargo",
            &["doc", "--no-deps", "--all-features"],
            &[("RUSTDOCFLAGS", "-D warnings")]
        ),
    ];
    if tool_available("cargo-audit") {
        gates.push(run_gate("audit", "cargo", &["audit"], &[]));
    }
    gates.push(run_gate(
        "quality self-check",
        "cargo",
        &[
            "run",
            "--quiet",
            "--bin",
            "cargo-qual",
            "--",
            "check",
            "src/"
        ],
        &[]
    ));
    gates
}

/// Builds the dry-run release plan text.
///
/// # Arguments
///
/// * `current` - Version currently declared in the manifest
/// * `next` - Version the bump would produce
///
/// # Returns
///
/// The plan text shown by `--dry-run`
pub fn plan_text(current: &Version, next: &Version) -> String {
    format!(
        concat!(
            "Release plan (dry run, nothing changed):\n",
            "  current version: {current}\n",
            "  new version:     {next}\n",
            "  local steps:\n",
            "    1. update version in Cargo.toml and Cargo.lock\n",
            "    2. commit: chore: bump version to {next}\n",
            "    3. push to origin main\n",
            "  CI then: updates CHANGELOG.md, creates tag v{next},\n",
            "           builds artifacts, creates the GitHub Release,\n",
            "           and publishes to crates.io\n"
        ),
        current = current,
        next = next
    )
}

/// Cuts a release: optional local checks, version bump, commit and push.
///
/// # Arguments
///
/// * `bump` - `patch`, `minor`, `major`, or an explicit `X.Y.Z`
/// * `dry_run` - Print the plan without touching anything
/// * `skip_checks` - Skip local quality gates (CI runs the full suite)
///
/// # Returns
///
/// `AppResult<()>` - Ok when the bump was pushed or the plan was printed
pub fn run_release(bump: &str, dry_run: bool, skip_checks: bool) -> AppResult<()> {
    let manifest = Path::new("Cargo.toml");
    let current = read_version(manifest)?;
    let next = bump_version(&current, bump)?;
    if dry_run {
        print!("{}", plan_text(&current, &next));
        return Ok(());
    }
    let branch = git(&["branch", "--show-current"])?;
    if branch != "main" {
        return Err(AppError::validation(format!(
            "Not on main branch (current: {branch}). Switch to main first."
        )));
    }
    if !git(&["status", "--porcelain"])?.is_empty() {
        return Err(AppError::validation(
            "Working tree is not clean. Commit or stash changes first."
        ));
    }
    if !skip_checks {
        println!("Running local quality gates...");
        let gates = run_gates();
        let failed: Vec<&Gate> = gates.iter().filter(|g| !g.passed).collect();
        if !failed.is_empty() {
            for gate in &failed {
                eprintln!("  X {} — {}", gate.name, gate.detail);
            }
            return Err(AppError::validation(format!(
                "{} quality gate(s) failed; release aborted (use --skip-checks to bypass)",
                failed.len()
            )));
        }
        println!("All quality gates passed.");
    }
    write_version(manifest, &next)?;
    let status = Command::new("cargo")
        .args(["metadata", "--offline", "--format-version", "1"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| AppError::internal(format!("failed to refresh Cargo.lock: {e}")))?;
    if !status.success() {
        return Err(AppError::internal(
            "failed to refresh Cargo.lock; run cargo check manually".to_string()
        ));
    }
    git(&["add", "Cargo.toml", "Cargo.lock"])?;
    git(&["commit", "-m", &format!("chore: bump version to {next}")])?;
    git(&["push", "origin", "main"])?;
    println!(
        "Pushed bump for v{next}. CI now updates the changelog, creates tag v{next}, \
         builds artifacts, creates the GitHub Release, and publishes to crates.io."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn version_parse_accepts_triples_only() {
        assert_eq!(
            Version::parse("1.2.3"),
            Some(Version {
                major: 1,
                minor: 2,
                patch: 3
            })
        );
        assert_eq!(Version::parse("1.2"), None);
        assert_eq!(Version::parse("1.2.3.4"), None);
        assert_eq!(Version::parse("a.b.c"), None);
        assert_eq!(Version::parse(""), None);
    }

    #[test]
    fn version_display_round_trips() {
        let version = Version {
            major: 0,
            minor: 8,
            patch: 0
        };
        assert_eq!(version.to_string(), "0.8.0");
        assert_eq!(Version::parse(&version.to_string()), Some(version));
    }

    #[test]
    fn bump_kinds_advance_the_right_component() {
        let current = Version {
            major: 0,
            minor: 7,
            patch: 0
        };
        assert_eq!(
            bump_version(&current, "patch").unwrap(),
            Version {
                major: 0,
                minor: 7,
                patch: 1
            }
        );
        assert_eq!(
            bump_version(&current, "minor").unwrap(),
            Version {
                major: 0,
                minor: 8,
                patch: 0
            }
        );
        assert_eq!(
            bump_version(&current, "major").unwrap(),
            Version {
                major: 1,
                minor: 0,
                patch: 0
            }
        );
    }

    #[test]
    fn bump_accepts_explicit_versions_and_rejects_junk() {
        let current = Version {
            major: 0,
            minor: 7,
            patch: 0
        };
        assert_eq!(
            bump_version(&current, "2.0.0").unwrap(),
            Version {
                major: 2,
                minor: 0,
                patch: 0
            }
        );
        assert!(bump_version(&current, "bogus").is_err());
        assert!(bump_version(&current, "").is_err());
    }

    #[test]
    fn read_and_write_version_round_trip_in_a_manifest() {
        let temp = TempDir::new().unwrap();
        let manifest = temp.path().join("Cargo.toml");
        fs::write(
            &manifest,
            concat!(
                "[package]\n",
                "name = \"cargo-quality\"\n",
                "version = \"0.7.0\"\n",
                "\n",
                "[dependencies]\n",
                "clap = \"4.5\"\n"
            )
        )
        .unwrap();
        assert_eq!(read_version(&manifest).unwrap().to_string(), "0.7.0");
        let next = Version {
            major: 0,
            minor: 8,
            patch: 0
        };
        write_version(&manifest, &next).unwrap();
        assert_eq!(read_version(&manifest).unwrap(), next);
        let content = fs::read_to_string(&manifest).unwrap();
        assert!(content.contains("name = \"cargo-quality\""));
        assert!(content.contains("clap = \"4.5\""));
        assert!(!content.contains("0.7.0"));
    }

    #[test]
    fn read_version_rejects_malformed_manifests() {
        let temp = TempDir::new().unwrap();
        let manifest = temp.path().join("Cargo.toml");
        fs::write(&manifest, "[package]\nname = \"x\"\n").unwrap();
        assert!(read_version(&manifest).is_err());
        fs::write(&manifest, "version = \"abc\"\n").unwrap();
        assert!(read_version(&manifest).is_err());
    }

    #[test]
    fn plan_text_mentions_the_bump_and_ci_steps() {
        let current = Version {
            major: 0,
            minor: 7,
            patch: 0
        };
        let next = Version {
            major: 0,
            minor: 8,
            patch: 0
        };
        let plan = plan_text(&current, &next);
        assert!(plan.contains("0.7.0"));
        assert!(plan.contains("0.8.0"));
        assert!(plan.contains("chore: bump version to 0.8.0"));
        assert!(plan.contains("crates.io"));
    }
}
