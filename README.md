# Bouncer

Bouncer is a planned free, open-source Rust CLI that checks AI agent Skills for malware. The goal is to install it once and stop having to ask your agent to inspect every Skill by hand.

**Status** — Design only. No protection is active.

## The experience

- At setup, discover known Skill directories, scan existing Skills, and summarize findings and actual protection coverage for each agent.
- Check new and changed Skills automatically. Cover package installs, clones, downloads and manual copies that land in monitored directories. Recheck changes to scripts and supporting files as well as SKILL.md.
- Print one short line on success. Give the agent structured findings with file locations and a plain-language explanation when intervention is needed. Keep notifications optional. No GUI or account.
- Allow new Skills that pass local checks even without a reputation history. Treat sensitive capabilities alone as informational. Block credible threats where enforcement is available. Disable agent overrides by default.
- Never silently remove existing files. Leave quarantine and override policy explicit.

## Engineering priorities

1. Prove the protection boundary. Start with Claude Code and Codex as candidates. Test whether each can stop a Skill before its instructions reach the model. Distinguish pre-use enforcement, directory monitoring and manual scans. A filesystem event alone cannot guarantee prevention. A pasted link or content read outside monitored paths may escape detection.
2. Evaluate existing scanners on benign fixtures and documented threat examples. Check license, coverage, false positives, runtime, dependencies and offline operation before selecting an engine. Never execute scanned Skill code. Keep the scanning interface reusable by Diffed.
3. Keep file analysis local. Use skills.sh audits for verified public sources only. Validate API authentication and version matching before relying on results. Never upload private files or private repository identifiers. Distinguish no audit, failed lookup and no findings.
4. Build a tiny event-driven Rust service and CLI. Measure idle CPU, memory, cold scans and repeat checks. Invalidate cached decisions when contents, rules or policy change. Keep remote lookups off the local scan path.
5. Publish a threat model, reproducible benchmarks, integration tests, coverage matrix and signed releases. Choose a simple agent-friendly installer. Expand coverage after verifying each integration.

Further agent candidates include Cursor, Gemini CLI, OpenCode, Windsurf, Pi, Hermes and OpenClaw. MCP servers and plugins are future scope. The first release focuses on Skills.
