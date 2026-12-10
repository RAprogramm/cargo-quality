// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! File system watch mode for automatic splitting on file changes.

use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
};

use masterror::AppError;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tracing::{debug, info, warn};

use crate::splitter::{SplitConfig, split_file};

/// Convert notify error to AppError.
fn notify_error_to_app(e: notify::Error) -> AppError {
    AppError::internal(format!("file watcher error: {e}"))
}

/// Watch configuration.
#[derive(Debug, Clone)]
pub struct WatchConfig {
    /// Debounce duration to avoid multiple rapid triggers.
    pub debounce_ms: u64,
    /// Whether to watch recursively.
    pub recursive: bool,
}

impl Default for WatchConfig {
    fn default() -> Self {
        Self {
            debounce_ms: 500,
            recursive: true,
        }
    }
}

/// Watch a directory or file for changes and auto-split on modification.
pub fn watch_and_split(
    path: &Path,
    config: &SplitConfig,
    watch_config: WatchConfig,
) -> Result<(), AppError> {
    let (tx, rx) = mpsc::channel();

    let mut watcher = RecommendedWatcher::new(
        move |res: Result<Event, notify::Error>| {
            if let Ok(event) = res {
                let _ = tx.send(event);
            }
        },
        Config::default()
            .with_poll_interval(Duration::from_millis(100))
            .with_compare_contents(true),
    )
    .map_err(notify_error_to_app)?;

    let watch_path = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    };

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
        watch_path.display(),
        watch_config.recursive
    );

    let mut last_event_time = std::time::Instant::now();
    let debounce = Duration::from_millis(watch_config.debounce_ms);

    for event in rx {
        // Filter for file modifications
        if !matches!(
            event.kind,
            EventKind::Modify(_) | EventKind::Create(_) | EventKind::Remove(_)
        ) {
            continue;
        }

        // Check if it's a Rust file
        let is_rust = event
            .paths
            .iter()
            .any(|p| p.extension().and_then(|e| e.to_str()) == Some("rs"));

        if !is_rust {
            continue;
        }

        // Debounce
        let now = std::time::Instant::now();
        if now.duration_since(last_event_time) < debounce {
            debug!("Debouncing event");
            continue;
        }
        last_event_time = now;

        for path in &event.paths {
            if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                info!("File changed: {}", path.display());
                if let Err(e) = split_file(path, config) {
                    warn!("Failed to split {}: {}", path.display(), e);
                } else {
                    info!("Successfully split {}", path.display());
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_watch_config_default() {
        let config = WatchConfig::default();
        assert_eq!(config.debounce_ms, 500);
        assert!(config.recursive);
    }
}
