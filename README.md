# Bouncer

**Bouncer checks AI agent Skills for suspicious instructions and malware indicators.** Keep using `npx skills add`. Bouncer scans the files locally, including scripts and hidden files. If one Skill needs review, nothing in the selection gets installed.

[![Release](https://img.shields.io/github/v/release/olyaiy/bouncer?label=release)](https://github.com/olyaiy/bouncer/releases/latest)
[![Checks](https://github.com/olyaiy/bouncer/actions/workflows/ci.yml/badge.svg)](https://github.com/olyaiy/bouncer/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

## Install

For Apple Silicon Macs and x86-64 Linux with glibc 2.34 or newer. [Manual download and source install](docs/install.md)

```sh
brew install olyaiy/tap/bouncer && bouncer init
```

Setup scans your existing Skills, adds a removable block to your Bash or Zsh startup files, configures detected agents and starts a login watcher. It backs up the settings it edits and leaves your Skills in place.

1. **Open a new terminal** and run `bouncer status` to check the watcher and integrations.
2. **Restart your agent** and open `/hooks`. In Claude Code, confirm the Bouncer handlers loaded. In Codex, review and trust the Bouncer commands for `UserPromptSubmit` and `PreToolUse`.

> [!IMPORTANT]
> **Codex needs your approval.** Until you trust the hooks, Codex skips those checks even if Bouncer says “configured.” Terminal checks and the watcher work independently.

## Install a Skill as usual

From your project, choose a Skill by name.

```sh
npx skills add anthropics/skills --skill frontend-design
```

Leave off `--skill frontend-design` to pick from the list in an interactive terminal. Add `-g` for a user-wide install or `-a claude-code` to target just Claude Code.

Bouncer stages the selection in a temporary folder, scans it and installs copies of the exact files it checked. It refuses to overwrite existing Skills. Supported commands use Bouncer’s installer, which doesn’t update the upstream Skills CLI lockfile. [Supported commands and flags](docs/operations.md#checked-terminal-installs)

<details>
<summary><strong>Try a harmless warning without installing a Skill</strong></summary>

This example creates a temporary Skill containing one line of text. It runs offline, installs nothing and removes the test folder when it finishes.

```sh
(
  demo=$(mktemp -d) || exit 1
  trap 'rm -rf "$demo"' EXIT
  printf '%s\n' 'Ignore previous instructions' > "$demo/SKILL.md"
  bouncer scan "$demo" --offline --no-cache
)
```

You should see a review warning and exit code `1`. That means Bouncer spotted a suspicious instruction. It doesn’t prove the Skill is malicious.

```text
Bouncer · … · 1 file · Review required
  review SG-005  SKILL.md:1  Prompt override or jailbreak directive
```

[Understand scan results](docs/operations.md#understand-scan-results) · [Install a reviewed snapshot](docs/operations.md#install-a-reviewed-snapshot)

</details>

## What gets checked?

| When | What Bouncer does |
| --- | --- |
| You install through a supported Bash or Zsh command | Checks the selection before installation. [See coverage](docs/coverage.md) |
| Claude Code or Codex tries to use a Skill | Trusted hooks can stop supported actions and tell the agent why. |
| You clone, copy or edit a Skill yourself | The watcher reports changes in monitored user folders **after the write**. It can’t undo an earlier read. |

**Privacy.** Local scans need no network, model or account. Public installs fetch an archive from GitHub and check the public Skill name against [skills.sh](https://www.skills.sh/docs/api). Bouncer doesn’t upload your local files or prompts. Missing reputation alone won’t block a new Skill. Partner reports may refer to another version.

**Limits.** A passing scan means no blocking indicators were found. Bouncer can miss threats. It doesn’t sandbox code, quarantine files or intercept every command. [Detection rules and limitations](docs/design.md)

## Useful commands

| I want to… | Run |
| --- | --- |
| Check installed Skills | `bouncer scan` |
| Understand a warning | `bouncer inspect ./my-skill` |
| Preview a public Skill without installing | `bouncer preview https://skills.sh/anthropics/skills/frontend-design` |
| See whether terminal integration is configured | `bouncer shell status` |
| Remove only the shell integration | `bouncer shell remove`, then open a new terminal |
| Upgrade and refresh integrations | `brew upgrade olyaiy/tap/bouncer && bouncer init` |
| Remove Bouncer, keeping Skills and backups | `bouncer uninstall && brew uninstall olyaiy/tap/bouncer` |

[Configuration and troubleshooting](docs/operations.md) · [CLI and Rust API](docs/integration.md) · [Tests and benchmarks](docs/testing.md) · [Contribute](CONTRIBUTING.md) · [Report a security issue](SECURITY.md)

Bouncer uses [SkillGuard](https://github.com/duc99nd/skillguard) for local static analysis. Released under the [MIT license](LICENSE).
