//! Shared application state.

use crate::error::{UiError, UiResult};
use crate::events::{self, TaskProgress};
use crate::schedule::Schedule;
use crate::windows;
use ferret_ai::client::Client;
use ferret_ai::models::{AiStatus, ModelConfig};
use ferret_clean::monitor::Monitor;
use ferret_clean::scanners::DiskMap;
use ferret_core::files::now;
use ferret_core::index::{FolderWatcher, Indexer};
use ferret_core::journal::Journal;
use ferret_core::ops::Engine;
use ferret_core::search::{Filters, search_names};
use ferret_core::store::{Settings, Store};
use ferret_core::task::Ctl;
use ferret_macos::host::MacHost;
use ferret_macos::pasteboard::{self, Content};
use ferret_macos::platform::MacPlatform;
use ferret_macos::text::MacText;
use ferret_plugins::{HostServices, PluginManager};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32};
use std::sync::mpsc::{RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// Everything commands share.
pub struct AppState {
    pub home: PathBuf,
    pub data: PathBuf,
    pub store: Arc<Store>,
    pub engine: Arc<Engine>,
    pub index: Arc<Indexer>,
    pub plugins: PluginManager,
    pub ai: Client,
    pub monitor: Mutex<Option<Monitor>>,
    pub folders: Mutex<Option<FolderWatcher>>,
    /// Sizes of apps and other packages, with their date and when they were measured.
    pub sizes: Mutex<HashMap<PathBuf, (i64, Instant, u64)>>,
    /// The latest disk map, so that opening its folders needs no new scan.
    pub map: Mutex<Option<DiskMap>>,
    /// Ferret changed files since the map was brought up to date.
    pub map_stale: AtomicBool,
    /// When the map was last brought up to date in the background. Held while that runs.
    pub map_refreshed: Mutex<Option<Instant>>,
    pub schedule: Schedule,
    pub apps: Mutex<(Option<Instant>, Vec<ferret_macos::workspace::AppRef>)>,
    /// App that was in front before the launcher.
    pub previous_app: AtomicI32,
    /// When the launcher was last asked to open.
    pub launcher_opened: Mutex<Option<Instant>>,
    /// Prepares documents for questions.
    pub meaning: Meaning,
    /// Stops the current index update when settings change.
    pub index_task: Mutex<Option<Ctl>>,
    tasks: Mutex<HashMap<String, Ctl>>,
}

struct Services {
    index: Arc<Indexer>,
}

impl HostServices for Services {
    fn search(&self, query: &str, limit: usize) -> ferret_core::Result<Vec<PathBuf>> {
        let names = self.index.names.read();
        let hits = search_names(
            names.records(),
            query,
            &Filters::default(),
            &HashMap::new(),
            limit,
        );
        Ok(hits.into_iter().map(|h| h.path).collect())
    }

    fn clipboard_text(&self) -> Option<String> {
        match pasteboard::read_recordable() {
            Some(Content::Text(t)) => Some(t),
            _ => None,
        }
    }
}

impl AppState {
    /// Opens all databases below `data`.
    pub fn open(home: PathBuf, data: PathBuf) -> UiResult<Self> {
        std::fs::create_dir_all(&data)
            .map_err(|e| UiError::from(ferret_core::CoreError::io(&data, e)))?;
        let store = Arc::new(Store::open(&data.join("ferret.db"))?);
        let journal = Arc::new(Journal::open(&data.join("journal.db"))?);
        journal.prune(now() - 90 * 86400)?;
        let engine = Arc::new(Engine::new(journal, Arc::new(MacPlatform)));
        let index = Arc::new(
            Indexer::open(store.clone(), &data, Arc::new(MacText))?.with_host(Arc::new(MacHost)),
        );
        let services = Arc::new(Services {
            index: index.clone(),
        });
        let plugins =
            PluginManager::new(data.join("plugins"), home.clone(), store.clone(), services)?;
        Ok(Self {
            home,
            data,
            store,
            engine,
            index,
            plugins,
            ai: Client::default(),
            monitor: Mutex::default(),
            folders: Mutex::default(),
            sizes: Mutex::default(),
            map: Mutex::default(),
            map_stale: AtomicBool::new(false),
            map_refreshed: Mutex::default(),
            schedule: Schedule::default(),
            apps: Mutex::default(),
            previous_app: AtomicI32::new(0),
            launcher_opened: Mutex::default(),
            meaning: Meaning::default(),
            index_task: Mutex::default(),
            tasks: Mutex::default(),
        })
    }

    pub fn settings(&self) -> UiResult<Settings> {
        Ok(self.store.settings()?)
    }

    pub fn models(&self) -> UiResult<ModelConfig> {
        Ok(ModelConfig::load(&self.data.join("models.toml"))?)
    }

    /// AI state; everything is off unless the user turned AI on.
    pub fn ai_status(&self) -> UiResult<AiStatus> {
        let s = self.settings()?;
        let memory = sysctl_memory();
        Ok(self.models()?.status(
            &self.ai,
            memory,
            s.ai_model.as_deref(),
            s.ai_embedding_model.as_deref(),
        ))
    }

    /// Stops a running task.
    pub fn cancel(&self, task: &str) {
        if let Some(c) = self.tasks.lock().get(task) {
            c.cancel();
        }
    }

    /// Runs `work` under a name so it reports progress and can be cancelled.
    pub fn task<T>(
        &self,
        app: &AppHandle,
        name: String,
        work: impl FnOnce(&Ctl) -> UiResult<T>,
    ) -> UiResult<T> {
        let last = Mutex::new(None::<Instant>);
        let (handle, id) = (app.clone(), name.clone());
        let ctl = Ctl::new(move |progress| {
            let mut last = last.lock();
            // Enough for a smooth bar without flooding the interface.
            if last.is_none_or(|t| t.elapsed().as_millis() > 80) {
                *last = Some(Instant::now());
                events::send(
                    &handle,
                    "task-progress",
                    TaskProgress {
                        task: id.clone(),
                        progress,
                    },
                );
            }
        });
        self.tasks.lock().insert(name.clone(), ctl.clone());
        let result = work(&ctl);
        self.tasks.lock().remove(&name);
        result
    }
}

/// Installed memory in bytes.
fn sysctl_memory() -> u64 {
    ferret_macos::system::memory()
}

/// Runs `work` on the main thread, as AppKit windows require, and waits for it.
pub fn on_main<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce() -> T + Send + 'static,
) -> UiResult<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(work());
    })?;
    rx.recv()
        .map_err(|_| UiError::new("app", "The app is closing."))
}

/// Updates the index in the background: names first, then contents.
pub fn update_index(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        if let Some(old) = state.index_task.lock().take() {
            old.cancel();
        }
        state.meaning.stop();
        let ctl = Ctl::default();
        *state.index_task.lock() = Some(ctl.clone());
        let done = (|| -> ferret_core::Result<()> {
            let settings = state.store.settings()?;
            if !settings.onboarded {
                return Ok(());
            }
            state.index.configure(&settings)?;
            let changed = app.clone();
            state.index.watch(move || {
                windows::index_changed(&changed);
                let state = changed.state::<AppState>();
                if let Err(e) = state.index.index_contents(&Ctl::default()) {
                    tracing::warn!(error = %e, "contents were not indexed");
                }
                state.meaning.wake(MEANING_DELAY);
            })?;
            state.index.catch_up(&ctl)?;
            windows::index_changed(&app);
            state.index.index_contents(&ctl)?;
            windows::index_changed(&app);
            state.meaning.wake(Duration::ZERO);
            Ok(())
        })();
        if let Err(e) = done {
            tracing::warn!(error = %e, "index update stopped");
        }
    });
}

/// Changed documents are prepared for questions after this time, so that saving a file many
/// times costs little.
const MEANING_DELAY: Duration = Duration::from_secs(60);
/// While energy is saved, this is how often Ferret looks whether that is over.
const ENERGY_CHECK: Duration = Duration::from_secs(120);

/// Handle to the thread that prepares documents for questions about their meaning.
#[derive(Default)]
pub struct Meaning {
    wake: Mutex<Option<Sender<Duration>>>,
    current: Mutex<Option<Ctl>>,
}

impl Meaning {
    /// Looks for changed documents after `delay`.
    fn wake(&self, delay: Duration) {
        if let Some(tx) = self.wake.lock().as_ref() {
            let _ = tx.send(delay);
        }
    }

    /// Stops the current work, for example because another model was chosen.
    fn stop(&self) {
        if let Some(ctl) = self.current.lock().as_ref() {
            ctl.cancel();
        }
    }
}

/// Starts the thread that prepares documents for questions.
pub fn start_meaning(app: &AppHandle) {
    let (tx, rx) = std::sync::mpsc::channel();
    *app.state::<AppState>().meaning.wake.lock() = Some(tx);
    let app = app.clone();
    std::thread::spawn(move || {
        while let Ok(delay) = rx.recv() {
            let end = Instant::now() + delay;
            // More changes in the meantime are part of the same look, and do not delay it.
            while let Ok(next) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                if next.is_zero() {
                    break;
                }
            }
            loop {
                match prepare_meaning(&app) {
                    Ok(true) => {}
                    Ok(false) => break,
                    Err(e) => {
                        tracing::warn!(message = e.message, "documents were not prepared");
                        break;
                    }
                }
                // Waits for the power cable. New settings are looked at right away.
                if let Err(RecvTimeoutError::Disconnected) = rx.recv_timeout(ENERGY_CHECK) {
                    return;
                }
            }
        }
    });
}

/// Returns true when documents are left because energy is being saved.
fn prepare_meaning(app: &AppHandle) -> UiResult<bool> {
    let state = app.state::<AppState>();
    if !state.settings()?.ai_enabled {
        return Ok(false);
    }
    if state.index.saves_energy() {
        return Ok(true);
    }
    let ctl = Ctl::default();
    *state.meaning.current.lock() = Some(ctl.clone());
    let Some(model) = state.ai_status()?.embedding else {
        return Ok(false);
    };
    ferret_ai::embed::update(&state.ai, &model, &state.index, &ctl)?;
    Ok(!state.index.files_without_vectors(&model, 1)?.is_empty())
}

/// Expands `~` in paths typed by a person.
pub fn expand(home: &Path, path: &str) -> PathBuf {
    match path.strip_prefix('~') {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(path),
    }
}
