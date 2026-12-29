//! Inspect agent Skills without network requests or subprocesses.
//!
//! Callers can inspect a directory with [Snapshot::read] or pass files directly.
//! A caller that publishes Skills should use the exact bytes in [Snapshot::files]
//! after checking the returned verdict. Propagate read failures as incomplete.
//!
//! ```
//! use bouncer::{SkillFile, Snapshot, Verdict, scan};
//!
//! let input = [("SKILL.md".into(), SkillFile {
//!     bytes: b"Summarize the project notes.".to_vec(),
//!     executable: false,
//! })];
//! let snapshot = Snapshot::from_files(input).unwrap();
//! let report = scan(&snapshot);
//! assert_eq!(report.verdict, Verdict::Pass);
//! assert_eq!(report.sha256, snapshot.digest());
//! ```
mod archive;
mod scan;
mod snapshot;

pub use archive::{GithubArchive, github_snapshot};
pub use scan::{ENGINE, Finding, Report, Verdict, scan};
pub use snapshot::{SkillFile, Snapshot, skill_directory};
