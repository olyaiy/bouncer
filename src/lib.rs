//! Local, deterministic inspection of agent Skills. No network or subprocesses.
mod snapshot;
pub use snapshot::{SkillFile, Snapshot, skill_directory};
mod scan;
pub use scan::{ENGINE, Finding, Report, Verdict, scan};
mod archive;
pub use archive::github_snapshot;
