//! Experimental isolation backend for Burnish checks.
#![forbid(unsafe_code)]

#[cfg(target_os = "macos")]
pub mod sandbox;
