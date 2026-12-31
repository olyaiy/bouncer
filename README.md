<h1 align="center"><picture><img src="docs/assets/bouncer.svg" width="820" alt=""></picture><br>Bouncer</h1>

<p align="center">
  <strong>A local scanner for AI agent Skills.</strong><br>
  Bouncer checks for prompt injection and malware when you run <code>npx skills add</code>.
</p>

<p align="center">
  <a href="https://alexo.ca/bouncer">alexo.ca/bouncer</a> &nbsp;·&nbsp;
  <a href="docs/operations.md">Docs</a> &nbsp;·&nbsp;
  <a href="https://github.com/olyaiy/bouncer/releases/latest">Releases</a>
</p>

## Install

```sh
brew install olyaiy/tap/bouncer && bouncer init
```

For Apple Silicon Macs and x86-64 Linux (glibc 2.34+). [Other install options](docs/install.md)

- **Terminal** — Open a new Bash or Zsh session and run `bouncer status`.
- **Claude Code** — Restart and check that the Bouncer handlers appear in `/hooks`.
- **Codex** — Restart and open `/hooks`. Review and trust Bouncer’s `UserPromptSubmit` and `PreToolUse` commands. **Codex skips untrusted hooks** even if they appear configured.

<details>
<summary>What does <code>bouncer init</code> change?</summary>

Setup scans your existing Skills, adds a removable block to your shell startup files, configures hooks for detected agents and starts a login watcher. It backs up the settings it edits and leaves your Skills in place. The terminal checks and watcher work independently of the agent hooks.

For a one-time scan, run `brew install olyaiy/tap/bouncer` followed by `bouncer scan`. You can skip `bouncer init`.

[Setup options](docs/operations.md#first-use-and-upgrades) · [Remove the integrations](docs/operations.md#rollback)

</details>

## Install a Skill as usual

```sh
npx skills add anthropics/skills --skill frontend-design
```

Bouncer copies each selected Skill to a temporary folder and scans it without running its code. The scan includes scripts and hidden files. If the checks pass, Bouncer installs the exact files it scanned.

<details>
<summary>Choose Skills, agents and install locations</summary>

Leave off `--skill frontend-design` to choose from a list in an interactive terminal. Add `-g` for a user-wide install or `-a claude-code` to target only Claude Code. Bouncer’s installer refuses to overwrite existing Skills and leaves the upstream Skills CLI lockfile unchanged.

[Supported commands and flags](docs/operations.md#checked-terminal-installs)

</details>

### What a warning looks like

If one Skill needs review, **nothing in the selection gets installed**. Here, the first line of `SKILL.md` tells the agent to ignore previous instructions.

```console
$ npx skills add ./notes-helper
Bouncer · Checking 1 Skill
Bouncer · notes-helper · 1 file · Review required
  review SG-005  SKILL.md:1  Prompt override or jailbreak directive
Bouncer · Review required · nothing installed.
```

<details>
<summary>Try this warning offline</summary>

This scans a temporary Skill and removes it without installing anything. Expect exit code `1`. A warning means the instruction deserves a closer look.

```sh
(
  demo=$(mktemp -d) || exit 1
  trap 'rm -rf "$demo"' EXIT
  printf '%s\n' 'Ignore previous instructions' > "$demo/SKILL.md"
  bouncer scan "$demo" --offline --no-cache
)
```

[Understand scan results](docs/operations.md#understand-scan-results) · [Install a reviewed snapshot](docs/operations.md#install-a-reviewed-snapshot)

</details>

## What gets checked?

| Where | When Bouncer checks |
| --- | --- |
| Bash and Zsh | Before a [supported install](docs/operations.md#checked-terminal-installs) writes to your project or user folder. |
| Claude Code and Codex | Trusted hooks can stop [supported actions](docs/coverage.md) and tell the agent why. |
| Manual copies and edits | The watcher reports changes in monitored user folders **after the write**. It can’t undo an earlier read. |

**Privacy.** Local scans work offline without a model or account. Bouncer never uploads your local files or prompts. For public installs, it fetches an archive from GitHub and checks the public Skill name against [skills.sh](https://www.skills.sh/docs/api).

**Limits.** A public report may cover a different version. A missing report alone won’t block an install. Bouncer can miss threats and doesn’t sandbox code, quarantine files or intercept every command. [Detection rules](docs/design.md)

## Useful commands

| Task | Command |
| --- | --- |
| Scan installed Skills | `bouncer scan` |
| Explain a warning | `bouncer inspect ./notes-helper` |
| [Preview a public Skill](docs/operations.md#install-a-reviewed-snapshot) | `bouncer preview gh:OWNER/REPO/SKILL` |
| Check shell setup | `bouncer shell status` |

<details>
<summary>Upgrade or uninstall Bouncer</summary>

To upgrade and refresh your integrations, run `brew upgrade olyaiy/tap/bouncer && bouncer init`.

To remove only the shell integration, run `bouncer shell remove` and open a new terminal.

To uninstall Bouncer and keep your Skills and backups, run `bouncer uninstall && brew uninstall olyaiy/tap/bouncer`.

</details>

---

[Troubleshooting](docs/operations.md#troubleshooting) · [CLI and Rust API](docs/integration.md) · [Tests and benchmarks](docs/testing.md) · [Contribute](CONTRIBUTING.md) · [Report a security issue](SECURITY.md)

Bouncer uses [SkillGuard](https://github.com/duc99nd/skillguard) for local static analysis. Released under the [MIT license](LICENSE).

[![Release](https://img.shields.io/github/v/release/olyaiy/bouncer?label=release)](https://github.com/olyaiy/bouncer/releases/latest)
[![Checks](https://github.com/olyaiy/bouncer/actions/workflows/ci.yml/badge.svg)](https://github.com/olyaiy/bouncer/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
