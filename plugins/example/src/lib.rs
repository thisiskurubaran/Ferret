//! Example Ferret plugin. See `docs/PLUGINS.md` for the API.
//!
//! Build it with `just plugin`, then install the `plugins/example` folder in
//! Ferret › Plugins.

use serde_json::{Value, json};

#[link(wasm_import_module = "ferret")]
unsafe extern "C" {
    /// Sends one JSON request to Ferret. The answer is packed as `pointer << 32 | length`.
    fn call(at: *const u8, len: usize) -> u64;
}

/// Ferret calls this to get memory for a message.
#[unsafe(no_mangle)]
pub extern "C" fn ferret_alloc(len: usize) -> *mut u8 {
    Box::leak(vec![0u8; len].into_boxed_slice()).as_mut_ptr()
}

/// Ferret calls this for every command, with `{"command": …, "input": …}`.
#[unsafe(no_mangle)]
pub extern "C" fn ferret_run(at: *mut u8, len: usize) -> u64 {
    let request = take(at, len);
    let input = request["input"].as_str().unwrap_or_default();
    let items = match request["command"].as_str() {
        Some("count") => count(input),
        _ => change_case(input),
    };
    let out = json!({ "items": items }).to_string().into_bytes().leak();
    (out.as_ptr() as u64) << 32 | out.len() as u64
}

fn take(at: *mut u8, len: usize) -> Value {
    // SAFETY: `at` and `len` come from `ferret_alloc` above, and each message is
    // handed over exactly once.
    let bytes = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(at, len)) };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn host(request: Value) -> Result<Value, String> {
    let text = request.to_string();
    // SAFETY: the pointer and length describe `text`, which outlives the call.
    let packed = unsafe { call(text.as_ptr(), text.len()) };
    let answer = take((packed >> 32) as usize as *mut u8, packed as u32 as usize);
    match answer["error"].as_str() {
        Some(e) => Err(e.into()),
        None => Ok(answer["ok"].clone()),
    }
}

fn copy(title: String, subtitle: &str) -> Value {
    json!({ "title": title, "subtitle": subtitle, "action": { "type": "copy", "text": title } })
}

fn count(input: &str) -> Vec<Value> {
    let is_path = input.starts_with("~/") || input.starts_with('/');
    let text = if is_path {
        match host(json!({ "fn": "read_text", "path": input })) {
            Ok(v) => v.as_str().unwrap_or_default().to_owned(),
            Err(e) => return vec![json!({ "title": "This file cannot be read", "subtitle": e })],
        }
    } else {
        input.to_owned()
    };
    let words = text.split_whitespace().count();
    let summary = format!("{} characters, {} lines", text.chars().count(), text.lines().count());
    vec![copy(format!("{words} words"), &summary)]
}

fn change_case(input: &str) -> Vec<Value> {
    if input.is_empty() {
        return vec![json!({ "title": "Type some text after “case”" })];
    }
    vec![
        copy(input.to_uppercase(), "Upper case"),
        copy(input.to_lowercase(), "Lower case"),
    ]
}
