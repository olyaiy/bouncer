# Bouncer

[![Checks](https://github.com/olyaiy/bouncer/actions/workflows/ci.yml/badge.svg)](https://github.com/olyaiy/bouncer/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Bouncer checks AI agent Skills for malware and suspicious instructions. It scans the folder around `SKILL.md`, including scripts, references and hidden files. It runs locally on macOS and Linux.

**Three places to catch a problem**

- **Before installation.** Preview a public or local Skill. Bouncer scans the files in memory and can install those exact bytes.
- **Before use.** Claude Code and Codex hooks can deny supported requests and tell the agent why.
- **After changes.** A small background process notices new and changed Skills in known folders, including copies made outside the CLI.

A watcher can report a change after it happens. It cannot guarantee that an agent hasn't already read it. Use the managed installer for the strongest protection. [See the coverage table](docs/coverage.md).

## Get started

Install from the [exact v0.1.0 source](https://github.com/olyaiy/bouncer/tree/faccf086bfde8ccebca48ed3123f3fbbb93bbda7) that [passed CI](https://github.com/olyaiy/bouncer/actions/runs/52379521541). Cargo builds it locally with the project's dependency lockfile. You'll need stable [Rust and Cargo](https://rustup.rs/) plus Xcode Command Line Tools on macOS or a C compiler and CMake on Linux.

```sh
cargo install --git https://github.com/olyaiy/bouncer --rev faccf086bfde8ccebca48ed3123f3fbbb93bbda7 --locked bouncer-cli
```

Enable protection for your user account and check its status.

```sh
bouncer init
bouncer status
```

`init` scans existing user Skills, backs up agent settings before merging hooks and starts the per-user watcher through launchd or systemd. It leaves existing Skills in place. To try it without changing agent settings or starting a service, run `bouncer scan --no-cache` instead.

**Restart your agent.** In Codex, open `/hooks` and review the Bouncer commands for `UserPromptSubmit` and `PreToolUse`. Trust them to enable enforcement. In Claude Code, use `/hooks` to confirm the handlers loaded. A configured hook can still be disabled or awaiting trust.

## Check a Skill

```sh
bouncer scan ./my-skill
bouncer inspect ./my-skill
bouncer scan --json
```

Scanning a path to `SKILL.md` includes its entire directory. `inspect` adds the content digest and informational findings. With no path, `scan` checks known user and project folders. Results include rule IDs and file locations, without matched source snippets.

```text
Bouncer · ./my-skill · 3 files · Review required
  review SG-005  SKILL.md:8  Prompt override or jailbreak directive
```

| Local result | Default action | CLI exit |
| --- | --- | --- |
| Pass | Allow. No matching indicators. | 0 |
| Info | Allow. A capability or other detail is worth surfacing. | 0 |
| Review | Stop for inspection. An exact review may be approved. | 1 |
| Block | Stop. A review approval cannot waive a block. | 1 |
| Incomplete | Stop. Bouncer could not inspect the full input. | 2 |

A pass is a point-in-time result. Static checks can miss new threats, and legitimate Skills can trigger a rule. Inspect sensitive code before granting access to credentials or important data.

## Install the version you checked

```sh
bouncer preview https://skills.sh/anthropics/skills/frontend-design
```

Read the results. If they are acceptable, copy the snapshot hash into the installation command.

```sh
bouncer install gh:anthropics/skills/frontend-design --agent claude --sha256 "$SNAPSHOT_HASH"
```

Set `SNAPSHOT_HASH` to the 64 hexadecimal characters printed by preview. The hash is optional. Including it catches a change between preview and install. To install a checked local folder for Codex, run `bouncer install ./my-skill --agent codex --offline`. Existing directories are never overwritten.

Public previews and installs download a public GitHub archive and request [skills.sh](https://www.skills.sh/docs/api) partner reports. Those reports refer to the public Skill name and may describe another version. A provider failure verdict or high/critical rating stops a managed install. An unavailable service or missing report is shown as unknown. A new Skill can still pass local checks.

Local scans, hooks and monitoring require no account, network, model or API key. Bouncer sends no Skill files or prompts to a scanning service.

## Manage protection

```sh
bouncer init --agent claude --agent codex
bouncer hooks status
bouncer watch --root ./team-skills
bouncer uninstall
```

Only one watcher runs per Bouncer home. Stop the login service with `bouncer service remove` before using a foreground watcher. `uninstall` removes Bouncer's hooks and service while retaining your Skills, backups, reports and binary. If installed through Cargo, remove the binary separately with `cargo uninstall bouncer-cli`.

- [Coverage by agent and installation path](docs/coverage.md)
- [Policy, local data, commands and troubleshooting](docs/operations.md)
- [Threat model and detection sources](docs/design.md)
- [Rust library and CLI integration](docs/integration.md)
- [Benchmarks and verification](docs/testing.md)
- [Security reports](SECURITY.md)

Bouncer uses [SkillGuard](https://github.com/duc99nd/skillguard) for local static analysis and adds campaign indicators and policy checks. Distributed under the [MIT license](LICENSE).
