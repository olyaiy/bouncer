use crate::state;
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
};

pub fn claude_dir() -> Result<PathBuf> {
    user_dir("CLAUDE_CONFIG_DIR", ".claude")
}

pub fn codex_dir() -> Result<PathBuf> {
    user_dir("CODEX_HOME", ".codex")
}

fn user_dir(var: &str, default: &str) -> Result<PathBuf> {
    let path = env::var_os(var).map_or(state::home()?.join(default), PathBuf::from);
    ensure!(path.is_absolute(), "{var} must be absolute");
    Ok(path)
}

pub fn user_roots() -> Result<Vec<PathBuf>> {
    let home = state::home()?;
    let mut roots = vec![claude_dir()?.join("skills"), codex_dir()?.join("skills")];
    roots.extend(
        [
            ".agents/skills",
            ".cursor/skills",
            ".gemini/skills",
            ".config/opencode/skills",
            ".codeium/windsurf/skills",
            ".pi/agent/skills",
            ".hermes/skills",
            ".openclaw/skills",
        ]
        .map(|p| home.join(p)),
    );
    Ok(roots)
}

pub fn project_roots(cwd: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for parent in cwd.ancestors() {
        roots.extend(
            [
                ".claude/skills",
                ".agents/skills",
                ".codex/skills",
                ".cursor/skills",
                ".gemini/skills",
                ".opencode/skills",
                ".windsurf/skills",
                ".pi/skills",
                ".hermes/skills",
            ]
            .map(|p| parent.join(p)),
        );
        if parent.join(".git").exists() {
            break;
        }
    }
    roots
}

#[derive(Default, Serialize)]
pub struct Inventory {
    pub skills: BTreeSet<PathBuf>,
    pub issues: Vec<String>,
}

pub fn discover(roots: &[PathBuf]) -> Inventory {
    let mut inventory = Inventory::default();
    let mut remaining = 16_384usize;
    for root in &roots
        .iter()
        .map(|r| r.canonicalize().unwrap_or_else(|_| r.clone()))
        .collect::<BTreeSet<_>>()
    {
        if let Err(error) = visit(root, 0, &mut remaining, &mut inventory) {
            inventory.issues.push(format!("{root:?}: {error:#}"));
        }
        if remaining == 0 {
            break;
        }
    }
    inventory
}

// Traverse categories (including .system) but stop at each Skill boundary.
// A symlink may name a single Skill, never a new directory tree to crawl.
fn visit(
    root: &Path,
    depth: usize,
    remaining: &mut usize,
    inventory: &mut Inventory,
) -> Result<()> {
    if !root.try_exists()? {
        if root.is_symlink() {
            anyhow::bail!("broken root link");
        }
        return Ok(());
    }
    if root.join("SKILL.md").try_exists()? || root.join("SKILL.md").is_symlink() {
        inventory.skills.insert(root.to_owned());
        return Ok(());
    }
    ensure!(depth < 8, "Skill discovery depth exceeded at {root:?}");
    for entry in fs::read_dir(root).context("cannot list Skill directory")? {
        ensure!(*remaining > 0, "Skill discovery entry limit exceeded");
        *remaining -= 1;
        let entry = entry?;
        if entry.file_name() == ".git" {
            continue;
        }
        let path = entry.path();
        if path.to_str().is_none() {
            inventory
                .issues
                .push(format!("Unsupported non-UTF-8 entry {path:?}"));
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            if path.join("SKILL.md").is_file() {
                inventory.skills.insert(path);
            } else {
                inventory.issues.push(format!("Unsupported link {path:?}"));
            }
        } else if kind.is_dir()
            && let Err(error) = visit(&path, depth + 1, remaining, inventory)
        {
            inventory.issues.push(format!("{path:?}: {error:#}"));
        }
    }
    Ok(())
}
