use crate::{inventory::Inventory, state::Cache};
use bouncer::{Report, Snapshot, Verdict};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub fn printable(input: &str) -> String {
    input.chars().map(|c| if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200b}'..='\u{200f}' | '\u{e0000}'..='\u{e007f}') { '�' } else { c }).collect()
}

#[derive(Serialize)]
pub struct Check {
    pub path: PathBuf,
    pub cached: bool,
    #[serde(flatten)]
    pub report: Option<Report>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Check {
    pub fn read(path: &Path, cache: &Cache) -> Self {
        match Snapshot::read(path) {
            Ok(snapshot) => {
                let (report, cached) = cache.inspect(&snapshot);
                Self {
                    path: path.into(),
                    cached,
                    report: Some(report),
                    error: None,
                }
            }
            Err(e) => Self {
                path: path.into(),
                cached: false,
                report: None,
                error: Some(format!("{e:#}")),
            },
        }
    }

    pub fn code(&self) -> u8 {
        self.report
            .as_ref()
            .map_or(2, |r| u8::from(r.verdict.denies()))
    }

    pub fn display(&self, verbose: bool) {
        let path = printable(&self.path.to_string_lossy());
        if let Some(ref r) = self.report {
            let files = if r.files == 1 { "file" } else { "files" };
            let result = match r.verdict {
                Verdict::Pass => "No threats detected".to_string(),
                Verdict::Info => {
                    format!("Allowed · {} informational", r.findings.len() + r.omitted)
                }
                Verdict::Review => "Review required".to_string(),
                Verdict::Block => "Blocked by policy".to_string(),
            };
            println!("Bouncer · {path} · {} {files} · {result}", r.files);
            if verbose {
                println!(
                    "  SHA-256 {}{}",
                    r.sha256,
                    if self.cached { " (cached)" } else { "" }
                );
            }
            let count = if verbose { r.findings.len() } else { 5 };
            for finding in r
                .findings
                .iter()
                .filter(|f| verbose || f.severity.denies())
                .take(count)
            {
                let line = finding.line.map(|l| format!(":{l}")).unwrap_or_default();
                println!(
                    "  {:<6} {}  {}{}  {}",
                    finding.severity.label(),
                    printable(&finding.rule),
                    printable(&finding.path),
                    line,
                    printable(&finding.title)
                );
            }
            if r.omitted > 0 || (!verbose && r.findings.len() > count) {
                println!("  {} findings total", r.findings.len() + r.omitted);
            }
        } else {
            println!(
                "Bouncer · {path} · Incomplete · {}",
                printable(self.error.as_deref().unwrap_or("unknown error"))
            );
        }
    }
}

#[derive(Serialize, Default)]
pub struct Summary {
    pub passed: usize,
    pub informational: usize,
    pub review: usize,
    pub blocked: usize,
    pub incomplete: usize,
}

#[derive(Serialize)]
pub struct Batch {
    pub summary: Summary,
    pub checks: Vec<Check>,
    pub issues: Vec<String>,
}

impl Batch {
    pub fn scan(inventory: Inventory, cache: &Cache) -> Self {
        let checks = inventory
            .skills
            .iter()
            .map(|p| Check::read(p, cache))
            .collect();
        Self::new(checks, inventory.issues)
    }

    pub fn new(checks: Vec<Check>, issues: Vec<String>) -> Self {
        let mut summary = Summary {
            incomplete: issues.len(),
            ..Summary::default()
        };
        for check in &checks {
            match check.report.as_ref().map(|r| r.verdict) {
                Some(Verdict::Pass) => summary.passed += 1,
                Some(Verdict::Info) => summary.informational += 1,
                Some(Verdict::Review) => summary.review += 1,
                Some(Verdict::Block) => summary.blocked += 1,
                None => summary.incomplete += 1,
            }
        }
        Self {
            summary,
            checks,
            issues,
        }
    }

    pub fn code(&self) -> u8 {
        if self.summary.incomplete > 0 {
            2
        } else {
            u8::from(self.summary.review + self.summary.blocked > 0)
        }
    }

    pub fn display(&self, verbose: bool) {
        for check in &self.checks {
            if verbose || check.code() != 0 {
                check.display(verbose);
            }
        }
        for issue in &self.issues {
            println!("Incomplete · {}", printable(issue));
        }
        let s = &self.summary;
        println!(
            "Bouncer · {} Skills · {} passed · {} informational · {} review · {} blocked · {} incomplete",
            self.checks.len(),
            s.passed,
            s.informational,
            s.review,
            s.blocked,
            s.incomplete
        );
    }
}

pub fn json(value: &impl Serialize) -> anyhow::Result<()> {
    serde_json::to_writer(std::io::stdout().lock(), value)?;
    println!();
    Ok(())
}
