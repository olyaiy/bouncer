# Design decisions

## What Bouncer can promise

The strongest point of control is an install that Bouncer owns. Read the candidate into a bounded snapshot outside the agent's search path, inspect it without running any part of it, and install only those bytes. Reject existing destinations. An external installer, a paste, or a clone can put text in front of a model before a filesystem notification arrives. A file watcher can report changes but cannot make those paths safe.

Prefer a supported pre-use decision on each agent. Never return an unconditional permission grant on success. Leave other policies in force. A denial should identify a rule and location without reflecting untrusted instructions or secrets back to the model.

- [Claude Code hooks](https://code.claude.com/docs/en/hooks) distinguish a model's Skill tool call (PreToolUse), a user's slash command (UserPromptExpansion), and injected commands (PreSkillShellCommand). Denying an injected command alone does not prevent the rest of the Skill loading. Descriptions, subagent preloading, plugin hooks and other discovery paths are separate concerns.
- [Codex hooks](https://developers.openai.com/codex/hooks/) cover selected local tools and prompt events. There is no documented universal pre-load veto for every Skill. User hooks need trust, and hook timeouts can permit tool execution. Treat explicit mentions and recognizable tool arguments as partial coverage.
- No hook is a sandbox. A process with the user's privileges can edit user settings, change files after inspection or stop the watcher. Limiting overrides in the CLI does not change that.

## Local scanner

Use [SkillGuard 0.1.6](https://github.com/duc99nd/skillguard) (MIT) through its in-memory Rust interface. It provides deterministic Unicode, prompt manipulation, credential and execution checks with no subprocess or remote service. Bouncer owns file access, resource limits, campaign indicators, confidence policy and reporting. Do not honor suppression comments supplied by a Skill. Never emit raw snippets.

[Cisco Skill Scanner](https://github.com/cisco-ai-defense/skill-scanner) (Apache-2.0) offers deeper optional analyzers but requires a Python environment. [Skillward](https://github.com/coroboros/skillward) (Apache-2.0) orchestrates external tools. Prefer the single native binary for the time-critical path. Neither alternative is required at runtime.

## Reputation

The [skills.sh audit API](https://www.skills.sh/docs/api) keys reports by source and slug. Its documented response has no binding to a commit or local file digest. Providers can disagree. The service documents authentication requirements, although an anonymous query returned partner data during development. Report authorization failures and outages separately from a missing audit. Never infer that a cached pass authenticates a local copy.

Keep ordinary local scans offline. Only request audits for explicit public coordinates. Do not infer public identifiers from local file content, remote URLs, the current repository, or environment credentials. Never send Skill bytes, prompts or local paths. Keep network access out of hook decisions.

## Policy

Capabilities such as network access or reading a credential path can be legitimate. Report isolated capabilities as information. Strong indicators, execution of hidden payloads and concrete combinations of dangerous behavior can stop a managed install or covered invocation. A read failure, resource limit or unsupported input is an incomplete scan, never a pass. Unknown popularity or absent audits alone are not grounds to deny a Skill.

### Local detection sources

The six SHA-256 values in [data/sha256.txt](../data/sha256.txt) and B101–B106 are based on Diffed's existing Skill scanner. Its campaign indicators include the [JFrog](https://research.jfrog.com/post/leaderboardcoup-skills-sh-campaign-windows-infostealer/) and [Snyk](https://snyk.io/blog/leaderboardcoup-skills-sh-malicious-agent-skills/) reporting on LeaderboardCoup. A matching identifier can also appear in a legitimate writeup. Bouncer distinguishes a request for review from an exact malicious file match.

## Limits and data handling

- Local reads use descriptor-relative opens with no link following inside the Skill. The top-level Skill directory itself can be a package-manager link. Only regular files and directories are accepted inside it. The local root's .git metadata is excluded. Scanning checks file and directory timestamps during reads. A concurrent writer can still change live files after inspection.
- Each Skill is limited to 2,048 entries, 24 path components, 16 MiB per file and 32 MiB total. Local discovery visits at most 16,384 entries and looks through eight levels of categories. Discovery stops at the first Skill manifest in a subtree.
- Text analysis accepts UTF-8 and byte-order-marked UTF-16. Text over 2 MiB, unrecognized binary content, archives and standalone programs require review. Recognized non-executable image and font assets receive hash and format checks only. No media parser, unpacker or runtime is invoked on those files.
- The public GitHub archive reader allows at most 64 MiB compressed, 128 MiB expanded and 50,000 entries. It never calls a general-purpose archive extraction routine. It selects the Skill prefix, rejects links, validates each relative filename and reads file contents under the Skill limits.
- Each report retains up to 128 findings, with higher-severity findings first. The count of omitted findings remains visible. A fixed title, relative path, optional line and rule ID replace raw snippets.
- Snapshot SHA-256 covers a versioned prefix, the sorted relative names, executable flags and file bytes. Each name and payload is length-prefixed. The digest identifies the scanned snapshot. Authorship and Git history are outside its scope.
