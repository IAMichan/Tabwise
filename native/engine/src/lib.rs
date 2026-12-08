//! Tabwise's engine, shared by the Windows app and the Linux daemon (used by the fcitx5 addon).
//!
//! Speed comes from four things: llama.cpp (`llama-server`) on the GPU with the model loaded once and warmed up, a
//! base model that simply continues the text (no chat template, no instructions to read), a prompt whose start stays
//! the same while you type so llama.cpp reuses its cache and only reads the new characters, and a request that is
//! dropped the moment another key comes in.

pub mod client;
pub mod config;
pub mod download;
pub mod eval;
pub mod log;
pub mod models;
pub mod paths;
pub mod prompt;
pub mod server;
pub mod service;
pub mod suggest;

pub use config::Config;
pub use service::{Engine, Field, Status};
