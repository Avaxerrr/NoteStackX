//! Portable installer configuration, package format and validation.
#![forbid(unsafe_code)]
mod config;
mod package;
pub use config::*;
pub use package::*;
