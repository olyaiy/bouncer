use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

pub struct Sandbox(pub TempDir);
impl Sandbox {
    pub fn new() -> Self {
        Self(tempdir().unwrap())
    }

    pub fn path(&self) -> &Path {
        self.0.path()
    }

    pub fn skill(&self, name: &str, body: &str) -> PathBuf {
        let dir = self.path().join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), body).unwrap();
        dir
    }

    pub fn cmd(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_bouncer"));
        cmd.current_dir(self.path())
            .env_clear()
            .env("HOME", self.path())
            .env("PATH", "/usr/bin:/bin");
        cmd
    }

    pub fn run(&self, args: &[&str], status: i32) -> Output {
        let out = self.cmd().args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(status), "{args:?} {out:?}");
        out
    }

    pub fn json(&self, args: &[&str], status: i32) -> serde_json::Value {
        let mut args = args.to_vec();
        args.push("--json");
        let out = self.run(&args, status);
        serde_json::from_slice(&out.stdout).unwrap()
    }
}
