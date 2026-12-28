//! Installing, approving and running plugins.

use crate::manifest::valid_id;
use crate::permissions::allowed_path;
use crate::{Manifest, Permission, PluginError, Result};
use ferret_core::error::IoContext;
use ferret_core::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use ts_rs::TS;
use wasmtime::{
    Caller, Config, Engine, Extern, Linker, Memory, Module, Store as WasmStore, StoreLimits,
    StoreLimitsBuilder,
};

const MAX_MEMORY: usize = 64 << 20;
const MAX_MODULE: u64 = 16 << 20;
const MAX_MESSAGE: usize = 4 << 20;
const MAX_READ: u64 = 1 << 20;
const TICK: Duration = Duration::from_millis(100);
/// Five seconds of running time.
const MAX_TICKS: u64 = 50;
const MAX_ITEMS: usize = 100;

/// Things plugins may use when permitted, provided by the app.
pub trait HostServices: Send + Sync {
    /// Paths whose names match.
    fn search(&self, query: &str, limit: usize) -> ferret_core::Result<Vec<PathBuf>>;
    /// Text on the clipboard, unless it is concealed.
    fn clipboard_text(&self) -> Option<String>;
}

/// What choosing a result does. Always needs a click or key press by the user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, rename = "PluginAction")]
pub enum Action {
    /// Copy text.
    Copy {
        /// Text.
        text: String,
    },
    /// Show a file in Ferret. It is not opened, because opening may run it.
    Reveal {
        /// Path.
        path: PathBuf,
    },
}

/// A result line. Shown as plain text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, rename = "PluginOutputItem")]
pub struct OutputItem {
    /// Title.
    pub title: String,
    /// Second line.
    #[serde(default)]
    pub subtitle: String,
    /// Action.
    #[serde(default)]
    pub action: Option<Action>,
}

/// Results of a command.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginOutput {
    /// Lines.
    #[serde(default)]
    pub items: Vec<OutputItem>,
}

/// An installed plugin.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PluginState {
    /// Description.
    pub manifest: Manifest,
    /// The user approved this exact version and its permissions.
    pub approved: bool,
}

struct Guest {
    permissions: Vec<Permission>,
    home: PathBuf,
    services: Arc<dyn HostServices>,
    limits: StoreLimits,
}

/// Manages the plugins in one folder.
pub struct PluginManager {
    dir: PathBuf,
    home: PathBuf,
    store: Arc<Store>,
    services: Arc<dyn HostServices>,
    engine: Engine,
}

const GRANTS: &str = "plugin_grants";

fn failed(e: impl std::fmt::Display) -> PluginError {
    PluginError::Failed(e.to_string())
}

impl PluginManager {
    /// Uses `dir` for installed plugins.
    pub fn new(
        dir: PathBuf,
        home: PathBuf,
        store: Arc<Store>,
        services: Arc<dyn HostServices>,
    ) -> Result<Self> {
        let mut config = Config::new();
        // The interpreter. Machine code made at run time would get the signed app killed by the
        // hardened runtime, unless the app gave up part of that protection.
        config.target("pulley64").map_err(failed)?;
        config.epoch_interruption(true);
        config.max_wasm_stack(512 << 10);
        let engine = Engine::new(&config).map_err(failed)?;
        std::fs::create_dir_all(&dir).at(&dir)?;
        Ok(Self {
            dir,
            home,
            store,
            services,
            engine,
        })
    }

    fn load(&self, folder: &Path) -> Result<(Manifest, Vec<u8>, String)> {
        let file = folder.join("plugin.toml");
        let text = std::fs::read_to_string(&file).at(&file)?;
        let manifest = Manifest::parse(&text)?;
        let wasm = folder.join(&manifest.wasm);
        let size = std::fs::symlink_metadata(&wasm).at(&wasm)?;
        if !size.is_file() || size.len() > MAX_MODULE {
            return Err(PluginError::Manifest(
                "the module is not a normal file or is too large".into(),
            ));
        }
        let bytes = std::fs::read(&wasm).at(&wasm)?;
        let mut hash = blake3::Hasher::new();
        hash.update(&(text.len() as u64).to_le_bytes());
        hash.update(text.as_bytes());
        hash.update(&bytes);
        Ok((manifest, bytes, hash.finalize().to_hex().to_string()))
    }

    fn grants(&self) -> Result<HashMap<String, String>> {
        Ok(self.store.get(GRANTS)?.unwrap_or_default())
    }

    /// Installed plugins. Broken ones are left out.
    pub fn list(&self) -> Result<Vec<PluginState>> {
        let grants = self.grants()?;
        let mut out: Vec<PluginState> = std::fs::read_dir(&self.dir)
            .at(&self.dir)?
            .flatten()
            .filter_map(|d| self.load(&d.path()).ok())
            .map(|(manifest, _, digest)| PluginState {
                approved: grants.get(&manifest.id) == Some(&digest),
                manifest,
            })
            .collect();
        out.sort_by_key(|p| p.manifest.name.to_lowercase());
        Ok(out)
    }

    /// Copies a plugin into Ferret. It cannot run until it is approved.
    pub fn install(&self, folder: &Path) -> Result<Manifest> {
        let (manifest, bytes, _) = self.load(folder)?;
        Module::validate(&self.engine, &bytes).map_err(failed)?;
        let text = std::fs::read(folder.join("plugin.toml")).at(folder)?;
        let dest = self.dir.join(&manifest.id);
        std::fs::create_dir_all(&dest).at(&dest)?;
        std::fs::write(dest.join(&manifest.wasm), bytes).at(&dest)?;
        std::fs::write(dest.join("plugin.toml"), text).at(&dest)?;
        Ok(manifest)
    }

    /// Records the user's decision for the version installed now. Any change to the
    /// plugin's code or permissions needs a new approval.
    pub fn approve(&self, id: &str, approved: bool) -> Result<()> {
        let (_, _, digest) = self.load(&self.folder(id)?)?;
        let mut grants = self.grants()?;
        if approved {
            grants.insert(id.into(), digest);
        } else {
            grants.remove(id);
        }
        Ok(self.store.set(GRANTS, &grants)?)
    }

    /// Removes Ferret's copy of a plugin.
    pub fn uninstall(&self, id: &str) -> Result<()> {
        let folder = self.folder(id)?;
        let mut grants = self.grants()?;
        grants.remove(id);
        self.store.set(GRANTS, &grants)?;
        std::fs::remove_dir_all(&folder).at(&folder)?;
        Ok(())
    }

    fn folder(&self, id: &str) -> Result<PathBuf> {
        let folder = self.dir.join(id);
        if !valid_id(id) || !folder.is_dir() {
            return Err(PluginError::Missing(id.into()));
        }
        Ok(folder)
    }

    /// Runs a command. The plugin gets a fresh sandbox each time.
    pub fn run(&self, id: &str, command: &str, input: &str) -> Result<PluginOutput> {
        let (manifest, bytes, digest) = self.load(&self.folder(id)?)?;
        if self.grants()?.get(id) != Some(&digest) {
            return Err(PluginError::NotApproved(manifest.name));
        }
        if !manifest.commands.iter().any(|c| c.name == command) {
            return Err(failed("unknown command"));
        }
        let module = Module::from_binary(&self.engine, &bytes).map_err(failed)?;
        let guest = Guest {
            permissions: manifest.permissions,
            home: self.home.clone(),
            services: self.services.clone(),
            limits: StoreLimitsBuilder::new()
                .memory_size(MAX_MEMORY)
                .instances(1)
                .memories(1)
                .tables(4)
                .build(),
        };
        let mut store = WasmStore::new(&self.engine, guest);
        store.limiter(|g| &mut g.limits);
        store.set_epoch_deadline(MAX_TICKS);
        let _clock = Clock::start(&self.engine)?;
        let mut linker: Linker<Guest> = Linker::new(&self.engine);
        linker
            .func_wrap("ferret", "call", host_call)
            .map_err(failed)?;
        let instance = linker.instantiate(&mut store, &module).map_err(failed)?;
        let run = instance
            .get_typed_func::<(u32, u32), u64>(&mut store, "ferret_run")
            .map_err(failed)?;
        let alloc = instance
            .get_typed_func::<u32, u32>(&mut store, "ferret_alloc")
            .map_err(failed)?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .ok_or_else(|| failed("it does not export its memory"))?;

        let request = json!({ "command": command, "input": input }).to_string();
        let at = alloc
            .call(&mut store, request.len() as u32)
            .map_err(explain)?;
        memory
            .write(&mut store, at as usize, request.as_bytes())
            .map_err(failed)?;
        let packed = run
            .call(&mut store, (at, request.len() as u32))
            .map_err(explain)?;
        let raw = slice(memory.data(&store), (packed >> 32) as u32, packed as u32)
            .ok_or_else(|| failed("its answer is outside its memory"))?;
        let mut out: PluginOutput = serde_json::from_slice(raw).map_err(failed)?;
        tidy(&mut out);
        Ok(out)
    }
}

fn explain(e: wasmtime::Error) -> PluginError {
    match e.downcast_ref::<wasmtime::Trap>() {
        Some(wasmtime::Trap::Interrupt) => failed("it took longer than five seconds"),
        Some(t) => failed(t),
        None => failed(e),
    }
}

fn slice(data: &[u8], at: u32, len: u32) -> Option<&[u8]> {
    let len = len as usize;
    (len <= MAX_MESSAGE)
        .then(|| data.get(at as usize..(at as usize).checked_add(len)?))
        .flatten()
}

/// Output is untrusted: cap it and drop control characters.
fn tidy(out: &mut PluginOutput) {
    out.items.truncate(MAX_ITEMS);
    for i in &mut out.items {
        for s in [&mut i.title, &mut i.subtitle] {
            *s = s.chars().filter(|c| !c.is_control()).take(500).collect();
        }
        if let Some(Action::Reveal { path }) = &i.action
            && !path.is_absolute()
        {
            i.action = None;
        }
    }
}

/// Counts the running time of a plugin. It ticks only while one runs, so that an idle app
/// lets the processor sleep.
struct Clock {
    /// Closing this channel stops the clock.
    _stop: std::sync::mpsc::Sender<()>,
}

impl Clock {
    fn start(engine: &Engine) -> Result<Self> {
        use std::sync::mpsc::{RecvTimeoutError, channel};
        let (stop, stopped) = channel::<()>();
        let engine = engine.weak();
        std::thread::Builder::new()
            .name("plugin-clock".into())
            .spawn(move || {
                while stopped.recv_timeout(TICK) == Err(RecvTimeoutError::Timeout) {
                    match engine.upgrade() {
                        Some(e) => e.increment_epoch(),
                        None => break,
                    }
                }
            })
            .map_err(failed)?;
        Ok(Self { _stop: stop })
    }
}

/// `ferret.call(ptr, len) -> (ptr << 32 | len)`: one JSON request, one JSON answer.
fn host_call(mut caller: Caller<'_, Guest>, at: u32, len: u32) -> wasmtime::Result<u64> {
    let memory = caller
        .get_export("memory")
        .and_then(Extern::into_memory)
        .ok_or_else(|| wasmtime::Error::msg("no memory"))?;
    let request: Value = slice(memory.data(&caller), at, len)
        .and_then(|b| serde_json::from_slice(b).ok())
        .ok_or_else(|| wasmtime::Error::msg("the host call is not valid"))?;
    let answer = match answer(caller.data(), &request) {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "error": e }),
    };
    reply(&mut caller, memory, &answer.to_string())
}

fn reply(caller: &mut Caller<'_, Guest>, memory: Memory, text: &str) -> wasmtime::Result<u64> {
    let alloc = caller
        .get_export("ferret_alloc")
        .and_then(Extern::into_func)
        .ok_or_else(|| wasmtime::Error::msg("no ferret_alloc"))?
        .typed::<u32, u32>(&*caller)?;
    let at = alloc.call(&mut *caller, text.len() as u32)?;
    memory.write(&mut *caller, at as usize, text.as_bytes())?;
    Ok(u64::from(at) << 32 | text.len() as u64)
}

fn answer(guest: &Guest, request: &Value) -> std::result::Result<Value, String> {
    let denied = || "permission denied".to_owned();
    let text = |key: &str| {
        request[key]
            .as_str()
            .ok_or_else(|| format!("“{key}” is missing"))
    };
    let file = || allowed_path(&guest.permissions, &guest.home, text("path").ok()?);
    match request["fn"].as_str() {
        Some("read_text") => {
            let path = file().ok_or_else(denied)?;
            let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
            if !meta.is_file() || ferret_core::files::is_dataless(&meta) {
                return Err("not a readable file".into());
            }
            let mut raw = Vec::new();
            std::fs::File::open(&path)
                .and_then(|f| f.take(MAX_READ).read_to_end(&mut raw))
                .map_err(|e| e.to_string())?;
            Ok(String::from_utf8_lossy(&raw).into())
        }
        Some("list_folder") => {
            let path = file().ok_or_else(denied)?;
            let items = ferret_core::files::list_dir(&path, false).map_err(|e| e.to_string())?;
            Ok(items
                .iter()
                .take(5000)
                .map(|e| json!({ "path": e.path, "name": e.name, "is_dir": e.is_dir, "size": e.size, "modified": e.modified }))
                .collect())
        }
        Some("search")
            if guest
                .permissions
                .iter()
                .any(|p| matches!(p, Permission::Search { .. })) =>
        {
            let limit = request["limit"].as_u64().unwrap_or(20).min(200) as usize;
            let hits = guest
                .services
                .search(text("query")?, limit)
                .map_err(|e| e.to_string())?;
            Ok(json!(hits))
        }
        Some("clipboard_text")
            if guest
                .permissions
                .iter()
                .any(|p| matches!(p, Permission::ReadClipboard { .. })) =>
        {
            Ok(json!(guest.services.clipboard_text()))
        }
        Some("search" | "clipboard_text") => Err(denied()),
        _ => Err("unknown function".into()),
    }
}
