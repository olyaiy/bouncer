# Coverage

## Where the decision happens

| Path | What Bouncer does | Limit |
| --- | --- | --- |
| `bouncer install` | Scans the snapshot, applies policy, verifies staged bytes, atomically publishes to a new directory | Does not inspect future downloads by the Skill |
| Claude Code Skill tool | Checks the named Skill on PreToolUse | Does not cover metadata already discovered by Claude |
| Claude Code slash command | Checks the command on UserPromptExpansion | Built-ins and unresolved sources are outside coverage |
| Claude Code injected shell command | Checks the containing Skill on PreSkillShellCommand | Denial stops the command, not every way the Skill can load |
| Claude Code Read | Checks a recognizable file path inside a Skill | Other tools and indirect references may differ |
| Codex explicit prompt | Checks recognizable `$name`, `@name` and Skill links on UserPromptSubmit | Not a universal gate on implicit Skill activation |
| Interactive Zsh and Bash | [Supported add and install commands](operations.md#checked-terminal-installs) go through the checked installer | Requires a fresh terminal after setup. Other shell commands run normally |
| Claude Code and Codex Bash | Rewrites a standalone literal Skills add or install command to use Bouncer. Pauses recognized compound or unsupported installers, use and update commands | Requires trusted hooks and a host with command rewriting. Normal sandbox write and network restrictions still apply |
| Clone, curl, editor write, copy, update or other installer | Watches configured roots, reports changes and invalidates results when bytes change | File events arrive after writes. No retroactive blocking |
| Pasted instructions or a raw URL in chat | No automatic fetch from the prompt | Use `bouncer preview` before reading or installing a public Skill |

Hooks require a compatible host, enabled settings and trust. Host behavior can change across versions. Agent configuration does not establish that an event actually fired. See the [Claude Code hook reference](https://code.claude.com/docs/en/hooks) and [Codex hook reference](https://developers.openai.com/codex/hooks/). Permissions the agent normally requires still apply when Bouncer passes a check.

## User directories

| Installation target | Destination | Hook integration |
| --- | --- | --- |
| `claude` | `~/.claude/skills` | Claude Code |
| `codex` | `~/.agents/skills` | Codex CLI |
| `cursor` | `~/.cursor/skills` | Monitoring only |
| `gemini` | `~/.gemini/skills` | Monitoring only |
| `opencode` | `~/.config/opencode/skills` | Monitoring only |
| `windsurf` | `~/.codeium/windsurf/skills` | Monitoring only |
| `pi` | `~/.pi/agent/skills` | Monitoring only |
| `hermes` | `~/.hermes/skills` | Monitoring only |
| `openclaw` | `~/.openclaw/skills` | Monitoring only |

Bouncer also scans `~/.codex/skills`, including its built-in categories. `CODEX_HOME` and `CLAUDE_CONFIG_DIR` override their respective configuration directories. The shared `~/.agents/skills` location stays under the user's home. Other tools may also load shared folders. A destination in the table means Bouncer knows where to put the files. It does not certify compatibility with every agent version.

The login watcher registers roots whose parents exist at startup. If a supported agent is installed later, rerun `bouncer init`. The foreground `watch --root PATH` option replaces that set. Only one watcher can hold the per-user lock at a time.

## Project directories

`bouncer scan` also looks for `skills` folders under `.agents`, `.claude`, `.codex`, `.cursor`, `.gemini`, `.opencode`, `.windsurf` and `.pi` or `.hermes` from the working directory up to the first Git root or filesystem root. Project folders are not watched globally. Use `bouncer scan --root PATH` for an explicit collection or `bouncer scan PATH` for a single Skill. The explicit `bouncer install` command targets user folders. Checked `skills add` defaults to the current project.

## Outside the boundary

Bouncer does not intercept system-wide file reads, already loaded instructions, plugin caches, remote agent sessions, arbitrary tool output or every shell expression. It does not police model behavior, scan MCP servers, run a sandbox or quarantine files. An agent with write access to the user's configuration can tamper with user-level controls. Put untrusted work in an isolated environment with minimal privileges.
