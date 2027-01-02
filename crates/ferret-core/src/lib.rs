//! Core of Ferret: indexing, search, journaled file operations and local storage.
//!
//! This crate knows nothing about Tauri or about macOS frameworks. Anything that
//! needs a native API goes through the [`platform::Platform`] and
//! [`index::extract::TextProvider`] traits, which `ferret-macos` implements.
#![forbid(unsafe_code)]

pub mod calc;
pub mod checksum;
pub mod compare;
pub mod error;
pub mod files;
pub mod git;
pub mod index;
pub mod journal;
pub mod ops;
pub mod organize;
pub mod platform;
pub mod search;
pub mod servers;
pub mod store;
pub mod tags;
pub mod task;

pub use error::{CoreError, Result};
