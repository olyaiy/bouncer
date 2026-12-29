# Bouncer

[![Checks](https://github.com/olyaiy/bouncer/actions/workflows/ci.yml/badge.svg)](https://github.com/olyaiy/bouncer/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Bouncer checks AI agent Skills for malware and suspicious instructions. It scans the folder around `SKILL.md`, including scripts, references and hidden files. It runs locally on macOS and Linux.

**Three places to catch a problem**

- **Before installation.** Keep using `npx skills add`. Bouncer stages supported installs, checks the selected Skills and installs only the files it inspected.
- **Before use.** Claude Code and Codex hooks can deny supported requests and tell the agent why.
- **After changes.** A small background process notices new and changed Skills in known folders, including copies made outside the CLI.

A watcher can report a change after it happens. It cannot guarantee that an agent hasn't already read it. Use a checked install for the strongest protection. [See the coverage table](docs/coverage.md).

## Get started

On Apple Silicon macOS or x86-64 Linux with glibc 2.34 or newer, install the native binary with Homebrew.

```sh
brew install olyaiy/tap/bouncer && bouncer init
```

`init` detects Claude Code and Codex, backs up settings before adding hooks, configures your Bash or Zsh startup files, scans installed user Skills and starts the login watcher through launchd or systemd. It leaves existing Skills in place. Use `--no-shell` to skip shell changes. See [other installation options](docs/install.md).

**Open a new terminal.** Run a normal install from your project.

```sh
npx skills add anthropics/skills
```

Pick Skill folders by name, or press Return for all. To select one directly, use `npx skills add anthropics/skills --skill frontend-design`. Add `-g` for user-wide installation. A rejected selection installs nothing. Use `bouncer shell status` to check setup and `bouncer shell remove` to remove only the terminal integration.

Bouncer handles supported commands with its own installer. It makes checked copies, never overwrites a Skill and does not maintain the upstream CLI's lockfile. [Supported commands and limitations](docs/operations.md#checked-terminal-installs).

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

Only one watcher runs per Bouncer home. Stop the login service with `bouncer service remove` before using a foreground watcher. `uninstall` removes Bouncer's shell integration, hooks and service while retaining your Skills, backups, reports and binary. To remove the binary afterwards, use `brew uninstall olyaiy/tap/bouncer` or `cargo uninstall bouncer-cli`.

- [Coverage by agent and installation path](docs/coverage.md)
- [Policy, local data, commands and troubleshooting](docs/operations.md)
- [Threat model and detection sources](docs/design.md)
- [Rust library and CLI integration](docs/integration.md)
- [Benchmarks and verification](docs/testing.md)
- [Security reports](SECURITY.md)

Bouncer uses [SkillGuard](https://github.com/duc99nd/skillguard) for local static analysis and adds campaign indicators and policy checks. Distributed under the [MIT license](LICENSE).
