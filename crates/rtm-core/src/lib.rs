//! All system access for RTaskManager: `sysinfo` sampling, PDH performance
//! counters, SRUM app history and the Win32 calls behind every list and action.
//!
//! This crate is linked **only** into the `rtm-agent` binary. The UI process
//! depends on `rtm-types` instead, so a render callback cannot reach a system
//! call even by accident — the symbol is not there. The dependency graph
//! enforces it; AGENTS.md only has to explain why.

pub mod etw;
pub mod info;
pub mod pdh;
pub mod sampler;
pub mod srum;
pub mod win;

pub use sampler::Sampler;
