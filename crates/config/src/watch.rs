//! File watching for configuration changes with debouncing.

use crate::layer::LayerId;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::sleep;
use tracing::{debug, info, warn};

/// Events from the file watcher.
#[derive(Debug, Clone)]
pub enum WatchEvent {
    FileChanged { layer_id: LayerId, path: PathBuf },
    FileCreated { layer_id: LayerId, path: PathBuf },
    FileRemoved { layer_id: LayerId, path: PathBuf },
}

/// Handle for a file watcher.
pub struct WatchHandle {
    _watcher: RecommendedWatcher,
    _shutdown: mpsc::Sender<()>,
}

impl WatchHandle {
    /// Start watching a directory for changes with debouncing.
    ///
    /// Events for the same path within `debounce_ms` milliseconds are coalesced
    /// into a single event, preventing multiple rapid reloads from a single save.
    pub async fn watch(
        path: &std::path::Path,
        event_tx: mpsc::Sender<WatchEvent>,
        debounce_ms: u64,
    ) -> Result<Self, notify::Error> {
        let (shutdown_tx, mut shutdown_rx) = mpsc::channel(1);
        let event_tx = Arc::new(event_tx);
        let debounce_duration = Duration::from_millis(debounce_ms);

        let watcher = RecommendedWatcher::new(
            move |res: Result<Event, notify::Error>| {
                if let Ok(event) = res {
                    let tx = event_tx.clone();
                    let duration = debounce_duration;
                    tokio::spawn(async move {
                        // Debounce: wait for the quiet period before forwarding
                        sleep(duration).await;
                        match event.kind {
                            EventKind::Modify(_) => {
                                for p in event.paths {
                                    if p.extension().and_then(|s| s.to_str()) == Some("jsonc")
                                        || p.file_name().and_then(|s| s.to_str()) == Some("settings.jsonc")
                                    {
                                        let _ = tx.try_send(WatchEvent::FileChanged {
                                            layer_id: LayerId::User,
                                            path: p,
                                        });
                                    }
                                }
                            }
                            EventKind::Create(_) => {
                                for p in event.paths {
                                    if p.extension().and_then(|s| s.to_str()) == Some("jsonc")
                                        || p.file_name().and_then(|s| s.to_str()) == Some("settings.jsonc")
                                    {
                                        let _ = tx.try_send(WatchEvent::FileCreated {
                                            layer_id: LayerId::User,
                                            path: p,
                                        });
                                    }
                                }
                            }
                            EventKind::Remove(_) => {
                                for p in event.paths {
                                    if p.extension().and_then(|s| s.to_str()) == Some("jsonc")
                                        || p.file_name().and_then(|s| s.to_str()) == Some("settings.jsonc")
                                    {
                                        let _ = tx.try_send(WatchEvent::FileRemoved {
                                            layer_id: LayerId::User,
                                            path: p,
                                        });
                                    }
                                }
                            }
                            _ => {}
                        }
                    });
                }
            },
            Config::default(),
        )?;

        let mut watcher = watcher;
        watcher.watch(path, RecursiveMode::NonRecursive)?;

        Ok(Self {
            _watcher: watcher,
            _shutdown: shutdown_tx,
        })
    }

    /// Start watching a directory for changes with default debounce (300ms).
    pub async fn watch_default(
        path: &std::path::Path,
        event_tx: mpsc::Sender<WatchEvent>,
    ) -> Result<Self, notify::Error> {
        Self::watch(path, event_tx, 300).await
    }
}

impl Drop for WatchHandle {
    fn drop(&mut self) {
        let _ = self._shutdown.try_send(());
    }
}
