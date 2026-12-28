//! Event-driven monitoring. This reports changes after writes, never claims to
//! veto them. No network, subprocess or periodic directory scan is needed.
use crate::{
    inventory,
    output::{self, Check, printable},
    state::{self, Cache},
};
use anyhow::{Context, Result, ensure};
use bouncer::Verdict;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{File, OpenOptions, TryLockError},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub sha256: Option<String>,
    pub verdict: Option<Verdict>,
    pub files: usize,
    pub top_rule: Option<String>,
}

impl From<&Check> for Entry {
    fn from(c: &Check) -> Self {
        let r = c.report.as_ref();
        Self {
            sha256: r.map(|r| r.sha256.clone()),
            verdict: r.map(|r| r.verdict),
            files: r.map_or(0, |r| r.files),
            top_rule: r.and_then(|r| r.findings.first()).map(|f| f.rule.clone()),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Journal {
    pub pid: u32,
    pub checked_at: u64,
    pub roots: Vec<PathBuf>,
    pub skills: BTreeMap<PathBuf, Entry>,
    pub issues: Vec<String>,
}

impl Journal {
    pub fn attention(&self) -> usize {
        self.skills
            .values()
            .filter(|s| s.verdict.is_none_or(Verdict::denies))
            .count()
            + self.issues.len()
    }
}

fn lock_file(root: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(root.join("watch.lock"))?;
    ensure!(file.metadata()?.is_file(), "invalid watcher lock");
    Ok(file)
}

pub fn status() -> Result<(bool, Option<Journal>)> {
    let root = state::root()?;
    if !root.try_exists()? {
        return Ok((false, None));
    }
    state::private_dir(&root)?;
    let file = lock_file(&root)?;
    let running = match file.try_lock() {
        Ok(()) => false,
        Err(TryLockError::WouldBlock) => true,
        Err(TryLockError::Error(e)) => return Err(e.into()),
    };
    let path = root.join("watch.json");
    let mut journal: Option<Journal> = if path.try_exists()? {
        Some(state::read_json(&path, 16 * 1024 * 1024)?)
    } else {
        None
    };
    if running {
        let mut owner = String::new();
        file.take(32).read_to_string(&mut owner)?;
        journal = journal.filter(|j| owner.trim() == j.pid.to_string());
    }
    Ok((running, journal))
}

type Events = Receiver<notify::Result<Event>>;

struct Monitor {
    watcher: RecommendedWatcher,
    events: Events,
    overflow: Arc<AtomicBool>,
    // Only existing roots and actual linked Skill targets are recursive.
    watches: BTreeMap<PathBuf, RecursiveMode>,
    identities: BTreeMap<PathBuf, (u64, u64)>,
    roots: Vec<PathBuf>,
    journal: Journal,
    cache: Cache,
    state: PathBuf,
    as_json: bool,
}

impl Monitor {
    fn start(roots: Vec<PathBuf>, cache: Cache, state: PathBuf, as_json: bool) -> Result<Self> {
        let (tx, events) = mpsc::sync_channel(256);
        let overflow = Arc::new(AtomicBool::new(false));
        let dropped = overflow.clone();
        let config = Config::default()
            .with_follow_symlinks(false)
            .with_fsevent_latency(Duration::from_millis(60));
        let watcher = RecommendedWatcher::new(
            move |event: notify::Result<Event>| {
                if matches!(&event, Ok(e) if matches!(e.kind,EventKind::Access(_))) {
                    return;
                }
                if tx.try_send(event).is_err() {
                    dropped.store(true, Ordering::Release);
                }
            },
            config,
        )?;
        Ok(Self {
            watcher,
            events,
            overflow,
            watches: BTreeMap::new(),
            identities: BTreeMap::new(),
            roots,
            journal: Journal::default(),
            cache,
            state,
            as_json,
        })
    }

    fn subscribe(&mut self, desired: &BTreeMap<PathBuf, RecursiveMode>) -> Result<()> {
        // A path can refer to a new inode after an atomic root swap. Re-arm
        // native watches even if the directory name stayed the same.
        let mut identities = BTreeMap::new();
        for path in desired.keys() {
            let meta = path.metadata()?;
            identities.insert(path.clone(), (meta.dev(), meta.ino()));
        }
        for (path, mode) in &self.watches {
            if desired.get(path) != Some(mode) || self.identities.get(path) != identities.get(path)
            {
                let _ = self.watcher.unwatch(path);
            }
        }
        for (path, mode) in desired {
            if self.watches.get(path) != Some(mode)
                || self.identities.get(path) != identities.get(path)
            {
                self.watcher
                    .watch(path, *mode)
                    .with_context(|| format!("cannot watch {path:?}"))?;
            }
        }
        self.identities = identities;
        self.watches = desired.clone();
        Ok(())
    }

    fn refresh(&mut self, changes: Option<&BTreeSet<PathBuf>>, initial: bool) -> Result<()> {
        use RecursiveMode::*;
        let mut desired = BTreeMap::new();
        let mut roots = BTreeSet::new();
        for path in &self.roots {
            if let Some(parent) = path.parent().filter(|d| d.is_dir()) {
                desired
                    .entry(parent.canonicalize()?)
                    .or_insert(NonRecursive);
            }
            if path.is_dir() {
                let canonical = path.canonicalize()?;
                ensure!(
                    !self.state.starts_with(&canonical),
                    "watch root contains Bouncer state"
                );
                roots.insert(canonical.clone());
                desired.insert(canonical, Recursive);
            }
        }
        ensure!(
            !desired.is_empty(),
            "no watchable Skill directories, use bouncer init or --root"
        );
        if initial {
            self.subscribe(&desired)?;
        }
        let roots = roots.into_iter().collect::<Vec<_>>();
        let inventory = inventory::discover(&roots);
        let mut links = BTreeMap::new();
        for skill in inventory.skills.iter().filter(|p| p.is_symlink()) {
            if let Ok(actual) = skill.canonicalize() {
                ensure!(
                    !self.state.starts_with(&actual),
                    "linked Skill contains Bouncer state"
                );
                desired.insert(actual.clone(), Recursive);
                links.insert(skill.clone(), actual);
            }
        }
        self.subscribe(&desired)?;
        let mut old = std::mem::take(&mut self.journal.skills);
        let mut alert = false;
        let mut next = BTreeMap::new();
        for path in inventory.skills {
            let before = old.remove(&path);
            let dirty = changes.is_none_or(|set| {
                set.iter().any(|p| {
                    related(&path, p) || links.get(&path).is_some_and(|link| related(link, p))
                })
            });
            if !dirty && let Some(previous) = before {
                next.insert(path, previous);
                continue;
            }
            let check = Check::read(&path, &self.cache);
            let entry = Entry::from(&check);
            if Some(&entry) != before.as_ref() && (!initial || check.code() != 0) {
                alert |= !initial && check.code() != 0;
                if self.as_json {
                    output::json(&json!({"event":"checked","check":check}))?;
                } else {
                    check.display(false);
                }
            }
            next.insert(path, entry);
        }
        for path in old.keys() {
            if self.as_json {
                output::json(&json!({"event":"removed","path":path}))?;
            } else {
                println!("Bouncer · {} · Removed", printable(&path.to_string_lossy()));
            }
        }
        self.journal = Journal {
            pid: std::process::id(),
            checked_at: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
            roots,
            skills: next,
            issues: inventory.issues,
        };
        state::write_json(&self.state.join("watch.json"), &self.journal)?;
        if initial || !self.journal.issues.is_empty() {
            if self.as_json {
                output::json(
                    &json!({"event":if initial {"ready"} else {"issues"},"roots":self.journal.roots,"skills":self.journal.skills.len(),"attention":self.journal.attention(),"issues":self.journal.issues}),
                )?;
            } else {
                for issue in &self.journal.issues {
                    println!("Incomplete · {}", printable(issue));
                }
                println!(
                    "Bouncer · Monitoring {} roots · {} Skills · {} need attention",
                    self.journal.roots.len(),
                    self.journal.skills.len(),
                    self.journal.attention()
                );
            }
        }
        if alert {
            crate::policy::notify();
        }
        std::io::stdout().flush()?;
        Ok(())
    }

    fn listen(&mut self) -> Result<()> {
        self.refresh(None, true)?;
        loop {
            // Sleep in the native event receiver until a write arrives. Bound
            // both the queue and debounce window under sustained activity.
            let mut event = self.events.recv()?;
            let start = Instant::now();
            let mut changed = BTreeSet::new();
            let mut full = false;
            loop {
                match event {
                    Ok(e) if !e.need_rescan() && !e.paths.is_empty() => {
                        for path in e.paths {
                            if self
                                .roots
                                .iter()
                                .chain(self.journal.roots.iter())
                                .any(|r| related(r, &path))
                                || self.watches.iter().any(|(r, m)| {
                                    *m == RecursiveMode::Recursive && related(r, &path)
                                })
                            {
                                changed.insert(path);
                            }
                        }
                    }
                    _ => full = true,
                }
                if changed.len() >= 1024 {
                    full = true;
                    break;
                }
                if start.elapsed() >= Duration::from_millis(800) {
                    break;
                }
                match self.events.recv_timeout(Duration::from_millis(120)) {
                    Ok(e) => event = e,
                    Err(_) => break,
                }
            }
            full |= self.overflow.swap(false, Ordering::AcqRel);
            if full || !changed.is_empty() {
                self.refresh((!full).then_some(&changed), false)?;
            }
        }
    }
}

fn related(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

pub fn run(requested: &[PathBuf], cache: Cache, as_json: bool) -> Result<u8> {
    let state = state::root()?;
    state::private_dir(&state)?;
    let mut lock = lock_file(&state)?;
    lock.try_lock()
        .context("a Bouncer watcher is already running")?;
    lock.set_len(0)?;
    writeln!(lock, "{}", std::process::id())?;
    let state = state.canonicalize()?;
    let requested = if requested.is_empty() {
        inventory::user_roots()?
    } else {
        requested.to_vec()
    };
    let mut roots = vec![];
    for path in requested {
        let path = std::path::absolute(path)?;
        if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
            roots.push(
                parent
                    .canonicalize()?
                    .join(path.file_name().context("invalid root")?),
            );
        }
    }
    Monitor::start(roots, cache, state, as_json)?.listen()?;
    Ok(0)
}
