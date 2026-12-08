//! The platform-free core of Nook Autocomplete for Windows: everything that decides what to suggest, without the
//! keyboard hook, the field reader or the windows (those live in `src-tauri`).
//!
//! - [`autocomplete`]: suggestions, prompts, settings, learning, statistics, emoji and the model engine.
//! - [`settings`]: the app's settings file.
//! - [`platform`]: the types the platform layer (`TextInput`) shares with the controller.
//! - Small helpers the extracted code needs from Nook, kept minimal: [`error`], [`i18n`], [`paths`], [`secrets`],
//!   [`text`], [`browser`], [`decay`], [`profile`], [`provider`] and [`http`].

pub mod autocomplete;
pub mod browser;
pub mod decay;
pub mod error;
pub mod http;
pub mod i18n;
pub mod paths;
pub mod platform;
pub mod profile;
pub mod provider;
pub mod secrets;
pub mod settings;
pub mod text;

pub use error::{NookError, Result};
