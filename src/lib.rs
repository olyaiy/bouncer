//! Local, deterministic inspection of agent Skills. No network or subprocesses.
mod snapshot;
pub use snapshot::{SkillFile, Snapshot, skill_directory};
