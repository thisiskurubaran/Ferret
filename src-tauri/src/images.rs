//! `ferret-img://localhost/<icon|thumb|clip>/<size>/<path or id>`: pictures for lists.

use crate::state::AppState;
use parking_lot::Mutex;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, Manager, UriSchemeResponder};

const MAX_CACHE: usize = 64 << 20;

#[derive(Default)]
struct Cache {
    items: HashMap<String, Arc<Vec<u8>>>,
    order: VecDeque<String>,
    bytes: usize,
}

impl Cache {
    fn put(&mut self, key: String, data: Arc<Vec<u8>>) {
        self.bytes += data.len();
        if let Some(old) = self.items.insert(key.clone(), data) {
            self.bytes -= old.len();
        } else {
            self.order.push_back(key);
        }
        while self.bytes > MAX_CACHE {
            let Some(old) = self.order.pop_front().and_then(|k| self.items.remove(&k)) else {
                break;
            };
            self.bytes -= old.len();
        }
    }
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);
static POOL: LazyLock<Option<rayon::ThreadPool>> = LazyLock::new(|| {
    rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .thread_name(|i| format!("images-{i}"))
        .build()
        .ok()
});

/// Percent-decodes a path.
fn decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            out.push(u8::from_str_radix(s.get(i + 1..i + 3)?, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn load(app: &AppHandle, path: &str) -> Option<Vec<u8>> {
    let mut parts = path.trim_start_matches('/').splitn(3, '/');
    let (kind, size, rest) = (
        parts.next()?,
        parts.next()?.parse().ok()?,
        decode(parts.next()?)?,
    );
    match kind {
        "clip" => app
            .state::<AppState>()
            .store
            .clip_image(rest.parse().ok()?)
            .ok()?,
        "icon" => ferret_macos::image::icon(&PathBuf::from(rest), size).ok(),
        "thumb" => {
            let path = PathBuf::from(rest);
            let meta = std::fs::symlink_metadata(&path).ok()?;
            // Making a preview of an iCloud-only file would download it.
            if ferret_core::files::is_dataless(&meta) {
                return ferret_macos::image::icon(&path, size).ok();
            }
            ferret_macos::image::thumbnail(&path, size)
                .or_else(|_| ferret_macos::image::icon(&path, size))
                .ok()
        }
        _ => None,
    }
}

pub fn respond(app: AppHandle, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let key = request.uri().to_string();
    let work = move || {
        let cached = CACHE.lock().items.get(&key).cloned();
        let data = cached.or_else(|| {
            let data = Arc::new(load(&app, request.uri().path())?);
            CACHE.lock().put(key, data.clone());
            Some(data)
        });
        let response = match data {
            Some(d) => Response::builder()
                .header(header::CONTENT_TYPE, "image/png")
                .header(header::CACHE_CONTROL, "max-age=600")
                .body(d.to_vec()),
            None => Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(vec![]),
        };
        if let Ok(r) = response {
            responder.respond(r);
        }
    };
    match &*POOL {
        Some(p) => p.spawn(work),
        None => work(),
    }
}
