mod common;
use common::Sandbox;
use std::{fs, os::unix::fs::symlink};

#[test]
fn guarded_add_checks_every_skill_before_any_publication() {
    let s = Sandbox::new();
    s.skill("repo/skills/alpha", "Hello");
    let bad = s.skill("repo/skills/zulu", "Hello");
    fs::write(bad.join("extra.txt"), "fruit9.wiki").unwrap();
    s.skill("repo/template", "An example");
    let result = s.json(
        &[
            "skills",
            "add",
            "./repo",
            "-a",
            "claude-code",
            "codex",
            "--offline",
        ],
        1,
    );
    assert_eq!(result["checks"].as_array().unwrap().len(), 2);
    assert_eq!(result["checks"][1]["verdict"], "block");
    assert!(result["installed"].as_array().unwrap().is_empty());
    assert!(!s.path().join(".agents").exists());
    assert!(!s.path().join(".claude").exists());
    let clean = s.json(
        &[
            "skills",
            "add",
            "./repo",
            "-s",
            "alpha",
            "-a",
            "claude-code",
            "codex",
            "--copy",
            "-y",
        ],
        0,
    );
    assert_eq!(clean["installed"].as_array().unwrap().len(), 2);
    for root in [".agents", ".claude"] {
        assert!(s.path().join(root).join("skills/alpha/SKILL.md").exists());
        assert!(!s.path().join(root).join("skills/zulu").exists());
    }
}

#[test]
fn respects_scope_list_and_destination_conflicts() {
    let s = Sandbox::new();
    s.skill("repo/one", "hello");
    s.skill("repo/two", "world");
    let project = s.path().join("project");
    fs::create_dir(&project).unwrap();
    let run = |extra: &[&str]| {
        s.cmd()
            .current_dir(&project)
            .args(["skills", "install", "../repo", "--agent", "codex"])
            .args(extra)
            .output()
            .unwrap()
    };
    assert!(run(&["--list"]).status.success());
    assert!(!project.join(".agents").exists());
    assert!(run(&["-g", "--skill", "two"]).status.success());
    assert!(s.path().join(".agents/skills/two/SKILL.md").exists());
    assert!(!run(&["-g"]).status.success());
    assert!(!s.path().join(".agents/skills/one").exists());
    assert!(run(&["--yes"]).status.success());
    for name in ["one", "two"] {
        assert!(
            project
                .join(".agents/skills")
                .join(name)
                .join("SKILL.md")
                .exists()
        );
    }
}

#[test]
fn refuses_unsafe_and_unsupported_inputs() {
    let s = Sandbox::new();
    let dir = s.skill("demo", "hello");
    s.run(&["skills", "add", "owner/repo", "--offline"], 2);
    s.run(&["skills", "add", "./demo", "--skill", "absent"], 2);
    s.run(&["skills", "add", "./demo", "--agent", "other"], 2);
    s.run(&["skills", "add", "./demo", "--unsupported"], 2);
    symlink("SKILL.md", dir.join("linked")).unwrap();
    s.run(&["skills", "add", "./demo"], 2);
    fs::remove_file(dir.join("linked")).unwrap();
    symlink(s.path(), s.path().join(".agents")).unwrap();
    s.run(&["skills", "add", "./demo", "--agent", "codex"], 2);
    assert!(!s.path().join("skills").exists());
}
