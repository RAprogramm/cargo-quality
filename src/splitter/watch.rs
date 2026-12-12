// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! File system watch mode for automatic splitting on file changes.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant}
};

use masterror::AppError;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tracing::{info, warn};

use crate::splitter::{SplitConfig, preview::preview_file};

fn notify_error_to_app(error: notify::Error) -> AppError {
    AppError::internal(format!("file watcher error: {error}"))
}

/// Watch configuration.
#[derive(Debug, Clone)]
pub struct WatchConfig {
    /// Debounce duration to avoid multiple rapid triggers.
    pub debounce_ms: u64,
    /// Whether to watch recursively.
    pub recursive:   bool
}

impl Default for WatchConfig {
    fn default() -> Self {
        Self {
            debounce_ms: 500,
            recursive:   true
        }
    }
}

/// Normalize a path for stable event comparisons.
fn normalized_path(path: &Path) -> PathBuf {
    path.canonicalize()
        .unwrap_or_else(|_| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()))
}

/// Return whether a path is a Rust source file.
fn is_rust_file(path: &Path) -> bool {
    path.extension().and_then(|extension| extension.to_str()) == Some("rs")
}

/// Return whether a path belongs to the watched target.
fn belongs_to_target(path: &Path, target: &Path, target_is_file: bool) -> bool {
    if target_is_file {
        path == target
    } else {
        path.starts_with(target)
    }
}

/// Collect relevant Rust paths from a filesystem event.
fn collect_event_paths(
    event: &Event,
    target: &Path,
    target_is_file: bool,
    generated_paths: &HashSet<PathBuf>,
    ignored_until: &mut HashMap<PathBuf, Instant>,
    now: Instant
) -> BTreeSet<PathBuf> {
    if !matches!(event.kind, EventKind::Modify(_) | EventKind::Create(_)) {
        return BTreeSet::new();
    }

    let mut paths = BTreeSet::new();
    for event_path in &event.paths {
        if !is_rust_file(event_path) {
            continue;
        }
        let path = normalized_path(event_path);
        if !belongs_to_target(&path, target, target_is_file) {
            continue;
        }
        if generated_paths.contains(&path) {
            continue;
        }
        let ignored_deadline = ignored_until.get(&path).copied();
        let temporarily_ignored = ignored_deadline.is_some_and(|deadline| deadline > now);
        if temporarily_ignored {
            continue;
        }
        ignored_until.remove(&path);
        paths.insert(path);
    }
    paths
}

/// Process pending source paths using the configured split threshold.
fn process_pending_paths(
    paths: &BTreeSet<PathBuf>,
    config: &SplitConfig,
    generated_paths: &mut HashSet<PathBuf>,
    ignored_until: &mut HashMap<PathBuf, Instant>,
    temporary_ignore_duration: Duration
) {
    for path in paths {
        let preview = match preview_file(path, config) {
            Ok(preview) => preview,
            Err(error) => {
                warn!("Failed to inspect {}: {}", path.display(), error);
                continue;
            }
        };
        if !preview.required {
            continue;
        }
        if config.dry_run {
            info!("Dry run: {}", preview);
            continue;
        }
        match preview.apply(config) {
            Ok(applied) => {
                info!("Successfully split {}", applied.source_path.display());
                let source_path = normalized_path(&applied.source_path);
                ignored_until.insert(source_path, Instant::now() + temporary_ignore_duration);
                for generated_file in applied.created_files {
                    generated_paths.insert(normalized_path(&generated_file));
                }
            }
            Err(error) => {
                warn!("Failed to split {}: {}", path.display(), error);
            }
        }
    }
}

/// Watch a directory or file for changes and auto-split on modification.
///
/// # Arguments
///
/// * `path` - File or directory to watch.
/// * `config` - Split configuration and thresholds.
/// * `watch_config` - Debounce and recursion settings.
///
/// # Returns
///
/// `AppResult<()>` when the watcher stops normally. Filesystem watcher errors
/// are returned to the caller.
pub fn watch_and_split(
    path: &Path,
    config: &SplitConfig,
    watch_config: WatchConfig
) -> Result<(), AppError> {
    if !path.exists() {
        return Err(AppError::validation(format!(
            "watch path does not exist: {}",
            path.display()
        )));
    }

    let target_is_file = path.is_file();
    if !target_is_file && !path.is_dir() {
        return Err(AppError::validation(format!(
            "watch path is not a file or directory: {}",
            path.display()
        )));
    }

    let target = normalized_path(path);
    let watch_path = if target_is_file {
        target
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        target.clone()
    };

    let (tx, rx) = mpsc::channel::<Result<Event, notify::Error>>();
    let mut watcher = RecommendedWatcher::new(
        move |result: Result<Event, notify::Error>| {
            let _ = tx.send(result);
        },
        Config::default()
            .with_poll_interval(Duration::from_millis(100))
            .with_compare_contents(true)
    )
    .map_err(notify_error_to_app)?;

    let mode = if watch_config.recursive {
        RecursiveMode::Recursive
    } else {
        RecursiveMode::NonRecursive
    };
    watcher
        .watch(&watch_path, mode)
        .map_err(notify_error_to_app)?;

    info!(
        "Watching {} for changes (recursive: {})",
        target.display(),
        watch_config.recursive
    );

    let debounce = Duration::from_millis(watch_config.debounce_ms);
    let temporary_ignore_duration = debounce.saturating_mul(2).max(Duration::from_secs(1));
    let mut generated_paths = HashSet::new();
    let mut ignored_until = HashMap::new();
    let mut pending_paths = BTreeSet::new();

    loop {
        let message = if pending_paths.is_empty() {
            match rx.recv() {
                Ok(message) => message,
                Err(_) => break
            }
        } else {
            match rx.recv_timeout(debounce) {
                Ok(message) => message,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    process_pending_paths(
                        &pending_paths,
                        config,
                        &mut generated_paths,
                        &mut ignored_until,
                        temporary_ignore_duration
                    );
                    pending_paths.clear();
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break
            }
        };

        let event = match message {
            Ok(event) => event,
            Err(error) => return Err(notify_error_to_app(error))
        };
        let relevant = collect_event_paths(
            &event,
            &target,
            target_is_file,
            &generated_paths,
            &mut ignored_until,
            Instant::now()
        );
        pending_paths.extend(relevant);
    }

    if !pending_paths.is_empty() {
        process_pending_paths(
            &pending_paths,
            config,
            &mut generated_paths,
            &mut ignored_until,
            temporary_ignore_duration
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use notify::event::{CreateKind, DataChange, ModifyKind};

    use super::*;

    #[test]
    fn test_watch_config_default() {
        let config = WatchConfig::default();
        assert_eq!(config.debounce_ms, 500);
        assert!(config.recursive);
    }

    #[test]
    fn test_collect_event_paths_filters_file_target() {
        let target = normalized_path(Path::new("src/main.rs"));
        let sibling = normalized_path(Path::new("src/other.rs"));
        let event = Event {
            kind:  EventKind::Create(CreateKind::File),
            paths: vec![target.clone(), sibling],
            attrs: Default::default()
        };
        let mut ignored_until = HashMap::new();
        let paths = collect_event_paths(
            &event,
            &target,
            true,
            &HashSet::new(),
            &mut ignored_until,
            Instant::now()
        );
        assert_eq!(paths, BTreeSet::from([target]));
    }

    #[test]
    fn test_collect_event_paths_ignores_generated_files() {
        let target = normalized_path(Path::new("."));
        let generated = normalized_path(Path::new("src/generated.rs"));
        let event = Event {
            kind:  EventKind::Modify(ModifyKind::Data(DataChange::Content)),
            paths: vec![generated.clone()],
            attrs: Default::default()
        };
        let generated_paths = HashSet::from([generated]);
        let mut ignored_until = HashMap::new();
        let paths = collect_event_paths(
            &event,
            &target,
            false,
            &generated_paths,
            &mut ignored_until,
            Instant::now()
        );
        assert!(paths.is_empty());
    }
}
