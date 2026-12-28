//! Network access is restricted to commands with an explicit public identifier.
//! Never read Git remotes, CLI credentials, local lockfiles or Skill instructions.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{io::Read, time::Duration};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicSkill {
    pub repo: String,
    pub slug: String,
    pub revision: String,
    pub folder: Option<String>,
}

pub fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.starts_with(['.', '-'])
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

impl PublicSkill {
    pub fn parse(source: &str) -> Result<Self> {
        let github = source.starts_with("https://github.com/");
        let name = [
            "https://skills.sh/",
            "https://www.skills.sh/",
            "https://github.com/",
            "gh:",
        ]
        .iter()
        .find_map(|prefix| source.strip_prefix(prefix))
        .unwrap_or(source);
        let parts = name.trim_end_matches('/').split('/').collect::<Vec<_>>();
        ensure!(
            parts.iter().enumerate().all(|(index, s)| valid_name(s)
                || (github
                    && index >= 4
                    && index + 1 < parts.len()
                    && matches!(*s, ".agents" | ".claude" | ".codex" | ".cursor"))),
            "invalid public Skill identifier"
        );
        let (owner, repo, slug, revision, folder) = match parts.as_slice() {
            [o, r] if github || source.starts_with("gh:") => {
                (*o, *r, *r, "HEAD", Some(String::new()))
            }
            [o, r, "blob", rev, "SKILL.md"] | [o, r, "tree", rev] if github => {
                (*o, *r, *r, *rev, Some(String::new()))
            }
            [o, r, s] if !github => (*o, *r, *s, "HEAD", None),
            [o, r, "tree", rev, path @ ..] if github && !path.is_empty() => {
                (*o, *r, path[path.len() - 1], *rev, Some(path.join("/")))
            }
            [o, r, "blob", rev, path @ .., "SKILL.md"] if github && !path.is_empty() => {
                (*o, *r, path[path.len() - 1], *rev, Some(path.join("/")))
            }
            _ => bail!("use gh:OWNER/REPO/SKILL, a skills.sh URL, or a GitHub Skill directory URL"),
        };
        ensure!(
            owner.len() <= 39 && repo.len() <= 100 && name.len() <= 1024,
            "public identifier too long"
        );
        Ok(Self {
            repo: format!("{owner}/{repo}"),
            slug: slug.into(),
            revision: revision.into(),
            folder,
        })
    }

    pub fn id(&self) -> String {
        format!("{}/{}", self.repo, self.slug)
    }

    pub fn verify_public_repo(&self) -> Result<()> {
        #[derive(Deserialize)]
        struct Repo {
            full_name: String,
            private: bool,
        }
        let (status, bytes) = get(
            &format!("https://api.github.com/repos/{}", self.repo),
            512 * 1024,
            6,
        )?;
        ensure!(
            status == 200,
            "cannot confirm a public GitHub repository (HTTP {status}), no audit requested"
        );
        let repo: Repo = serde_json::from_slice(&bytes)?;
        ensure!(
            !repo.private && repo.full_name.eq_ignore_ascii_case(&self.repo),
            "public repository mismatch"
        );
        Ok(())
    }

    pub fn audit(&self) -> Audit {
        match get(
            &format!("https://skills.sh/api/v1/skills/audit/{}", self.id()),
            512 * 1024,
            5,
        ) {
            Ok((status, bytes)) => parse_audit(&self.id(), status, &bytes),
            Err(_) => Audit::Unavailable,
        }
    }
}

pub fn get(url: &str, max: usize, seconds: u64) -> Result<(u16, Vec<u8>)> {
    let config = ureq::Agent::config_builder()
        .user_agent(concat!("Bouncer/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut req = agent.get(url);
    if url.starts_with("https://skills.sh/api/v1/skills/audit/")
        && let Ok(token) = std::env::var("BOUNCER_VERCEL_OIDC_TOKEN")
    {
        req = req.header("Authorization", format!("Bearer {token}"));
    }
    let response = req.call().context("public request failed")?;
    let status = response.status().as_u16();
    if status != 200 {
        return Ok((status, vec![]));
    }
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= max, "response exceeds size limit");
    Ok((status, bytes))
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Partner {
    slug: String,
    status: String,
    #[serde(rename = "riskLevel")]
    risk: Option<String>,
}

#[derive(Debug, Serialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Signal {
    NoAlerts,
    Warning,
    HighRisk,
    Unknown,
}

#[derive(Debug, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Audit {
    Missing,
    Unauthorized,
    Unavailable,
    Invalid,
    Report { partners: Vec<Partner> },
}

impl Audit {
    pub fn signal(&self) -> Signal {
        let Self::Report { partners } = self else {
            return Signal::Unknown;
        };
        if partners
            .iter()
            .any(|p| p.status == "fail" || matches!(p.risk.as_deref(), Some("HIGH" | "CRITICAL")))
        {
            Signal::HighRisk
        } else if partners
            .iter()
            .any(|p| p.status == "warn" || p.risk.as_deref() == Some("MEDIUM"))
        {
            Signal::Warning
        } else if partners.iter().all(|p| {
            p.status == "pass" && matches!(p.risk.as_deref(), None | Some("NONE" | "SAFE" | "LOW"))
        }) {
            Signal::NoAlerts
        } else {
            Signal::Unknown
        }
    }

    pub fn display(&self) {
        let note = match self {
            Self::Missing => "no audit found",
            Self::Unavailable => "service unavailable",
            Self::Unauthorized => "authorization required",
            Self::Invalid => "invalid response",
            Self::Report { partners } => {
                println!("skills.sh · public reputation only · no version match");
                for p in partners {
                    println!(
                        "  {} · {} · {}",
                        p.slug,
                        p.status,
                        p.risk.as_deref().unwrap_or("unrated")
                    );
                }
                return;
            }
        };
        println!("skills.sh · {note} · reputation unknown");
    }
}

fn parse_audit(id: &str, status: u16, body: &[u8]) -> Audit {
    match status {
        404 => return Audit::Missing,
        401 | 403 => return Audit::Unauthorized,
        200 => (),
        _ => return Audit::Unavailable,
    }
    #[derive(Deserialize)]
    struct Response {
        id: String,
        audits: Vec<Partner>,
    }
    let Ok(resp) = serde_json::from_slice::<Response>(body) else {
        return Audit::Invalid;
    };
    if !resp.id.eq_ignore_ascii_case(id)
        || resp.audits.len() > 32
        || resp.audits.iter().any(|p| {
            !valid_name(&p.slug)
                || !valid_name(&p.status)
                || p.risk.as_deref().is_some_and(|risk| !valid_name(risk))
        })
    {
        return Audit::Invalid;
    }
    if resp.audits.is_empty() {
        return Audit::Missing;
    }
    Audit::Report {
        partners: resp.audits,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_explicit_coordinates() {
        let id = PublicSkill::parse("https://skills.sh/org/repo/test").unwrap();
        assert_eq!(id.id(), "org/repo/test");
        let gh = PublicSkill::parse("https://github.com/org/repo/blob/main/skills/test/SKILL.md")
            .unwrap();
        assert_eq!(gh.id(), id.id());
        assert_eq!(gh.folder.as_deref(), Some("skills/test"));
        let hidden =
            PublicSkill::parse("https://github.com/org/repo/tree/main/.claude/skills/test")
                .unwrap();
        assert_eq!(hidden.folder.as_deref(), Some(".claude/skills/test"));
        let root = PublicSkill::parse("https://github.com/org/root/blob/main/SKILL.md").unwrap();
        assert_eq!(root.folder.as_deref(), Some(""));
        assert_eq!(root.id(), "org/root/root");
        assert!(PublicSkill::parse("https://github.com/org/repo/tree/main/.git/files").is_err());
        for input in [
            "file:///etc/passwd",
            "../org/repo",
            "a/b/..",
            "a/b/a%2fb",
            "o/r/name?auth=x",
            "https://github.com.evil.invalid/o/r/test",
            "https://github.com/o/r/tree/main/../test",
        ] {
            assert!(PublicSkill::parse(input).is_err(), "{input}");
        }
    }

    #[test]
    fn rejects_mismatches_and_omits_untrusted_summaries() {
        let data=br#"{"id":"o/r/s","audits":[{"slug":"one","status":"pass","summary":"hidden"},{"slug":"two","status":"fail","riskLevel":"CRITICAL"}]}"#;
        let a = parse_audit("o/r/s", 200, data);
        assert_eq!(a.signal(), Signal::HighRisk);
        assert!(!serde_json::to_string(&a).unwrap().contains("hidden"));
        assert!(matches!(parse_audit("o/r/x", 200, data), Audit::Invalid));
        for status in [401, 404, 429, 500] {
            assert_eq!(parse_audit("o/r/s", status, data).signal(), Signal::Unknown);
        }
        assert_eq!(parse_audit("o/r/s", 200, b"{}").signal(), Signal::Unknown);
    }
}
