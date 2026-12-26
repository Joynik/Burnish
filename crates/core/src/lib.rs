//! Experimental isolation backend for Burnish checks.
#![forbid(unsafe_code)]

pub mod adapters;
mod bun;
pub mod cases;
pub mod coverage;
pub mod custom;
pub mod desktop_api;
pub mod diagnostics;
mod discovery;
pub mod doctor;
pub mod engine;
mod exclusions;
mod fingerprint;
pub mod git_scope;
pub mod history;
mod incremental;
pub mod inspection;
pub mod inventory;
pub mod jobs;
pub mod links;
pub mod maintenance;
pub mod native;
pub mod outcome;
pub mod output;
pub mod packs;
pub mod parser;
pub mod plan;
pub mod quality;
pub mod replay;
mod ruff;
pub mod sandbox;
pub mod settings;
pub mod snapshots;
pub mod store;
pub mod sync;

mod run_store;
mod runner;
pub mod signed;
mod workspace;
