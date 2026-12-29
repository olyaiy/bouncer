# Operating Bouncer

## First use and upgrades

Run `bouncer init` as your ordinary user. Use `--agent claude` and/or `--agent codex` to select integrations explicitly. Otherwise Bouncer detects configuration directories and agent executables on PATH. `--no-shell` skips shell profile changes. `--no-hooks` skips agent changes. `--no-service` skips service registration. These flags do not turn off an existing integration.

To upgrade through Homebrew, run `brew update` and `brew upgrade olyaiy/tap/bouncer`. For a source installation, rerun the Cargo install command with the new commit. Run `bouncer init` from the new binary to update paths and restart the watcher. Restart your agents and review any new hook definitions. A nonzero exit after setup may indicate a finding during the initial inventory. Check `bouncer status` before assuming setup failed.

## Checked terminal installs

Open a fresh interactive Bash or Zsh terminal after setup. Check `type npx` for a shell function and `bouncer shell status` for the profile configuration. The integration leaves existing aliases and functions in control. It never replaces your package manager executables. To undo it, run `bouncer shell remove` and open a new terminal. Re-enable with `bouncer shell install`.

```sh
npx skills add anthropics/skills --list
npx skills add anthropics/skills --skill frontend-design -a claude-code codex
npx skills add ./my-skill --global -a codex --offline
```

- Supported launchers are `npx skills`, `bunx skills`, `pnpm dlx skills`, `yarn dlx skills` and `skills` with the `add` or `install` verb. Bouncer also recognizes `skills@latest` and an initial `-y` or `--yes` for npx and bunx. These forms run Bouncer's native installer without downloading or running an npm package. Other shell commands pass through to the original tool.
- Supply one public GitHub `owner/repo`, GitHub directory or manifest URL, skills.sh URL, or local directory starting with `./`, `../` or `/`. The shorthand supports `owner/repo@skill`, a full commit or a v-prefixed numeric release tag. Private repositories require a local checkout. Public fetches use anonymous GitHub archives. Only public identifiers are used for skills.sh reputation checks.
- Collections use the immediate children of `skills/`, `.agents/skills/`, `.claude/skills/` or `.codex/skills/`. Folder names identify Skills. Use `-s` or `--skill` to select names, `-l` or `--list` to list them. In an interactive terminal, choose names separated by spaces. Return, `-y`, or noninteractive input selects all unless you specified names. A selection can contain up to 64 Skills and 128 MiB of Skill files.
- By default, install into the current project for detected agents, falling back to `.agents/skills`. Set `-a` or `--agent` explicitly to narrow this. Claude Code uses `.claude/skills`, Windsurf uses `.windsurf/skills`, Hermes uses `.hermes/skills`, OpenClaw uses `skills` and other supported agents share `.agents/skills`. Use `-g` for [user destinations](coverage.md#user-directories), with Pi using the shared `.agents/skills` directory for this command. `--all` targets all supported agents. Each destination receives an independent copy, including when `--copy` is omitted.
- Bouncer checks the entire selection in private temporary storage and verifies the content before publication. Review, block, incomplete reads and high-risk public results stop the batch under the default policy. Missing reputation is reported separately. Each final directory rename is atomic. A filesystem failure during the final renames can leave a partial set of already checked Skills. There is no automatic overwrite, upstream lockfile update or rollback of external changes.

Bouncer backs up edited profiles in its private backups directory. Zsh uses `.zshrc` under `ZDOTDIR` or home. Bash uses `.bashrc` and the first login profile. Both source the managed `terminal.sh`. Unsupported shells, pre-existing aliases or functions, version-specific npm launchers, direct executable paths and scripts that skip startup files may bypass the shell integration. A watcher can report writes in monitored directories afterwards. Run `bouncer init` after upgrading to refresh executable paths.

## Install a reviewed snapshot

To check one public Skill before deciding whether to install it, run the preview first.

```sh
bouncer preview https://skills.sh/anthropics/skills/frontend-design
```

If you accept the result, replace `HASH_FROM_PREVIEW` with the 64-character SHA-256 printed by the preview. This example installs into your user-level Claude Code directory.

```sh
bouncer install gh:anthropics/skills/frontend-design --agent claude --sha256 HASH_FROM_PREVIEW
```

Bouncer stops if the snapshot changed between commands. Matching the hash does not waive a finding. For a local folder, use `bouncer install ./my-skill --agent codex --offline`.

## Understand scan results

| Result | Default behavior | Scan exit code |
| --- | --- | --- |
| Pass | Allow. No matching indicators. | 0 |
| Info | Allow and report a capability worth noting. | 0 |
| Review | Stop for inspection. You can approve the exact reviewed snapshot. | 1 |
| Block | Stop. Review approvals cannot override a block. | 1 |
| Incomplete | Stop. Bouncer could not inspect the full input. | 2 |

## Policy

The user config is `~/.bouncer/config.json`. `init` creates it with these defaults.

```json
{
  "offline": false,
  "native_notifications": false,
  "allow_agent_overrides": false,
  "reviewed_sha256": []
}
```

- **offline** disables requests even for public commands. The global `--offline` flag also works for a single invocation.
- **native_notifications** enables a best-effort system notification when a watched Skill changes to a concerning state or an invocation is denied for a finding. The notification contains no Skill text. macOS uses the system notification service through osascript. Linux needs notify-send. System settings can suppress these messages.
- **reviewed_sha256** is a list of full snapshot hashes for review findings you have personally investigated. Any change in scanned file contents, names or executable bits invalidates that approval. Remove a hash to revoke it. Manual entries persist across scanner upgrades.
- **allow_agent_overrides** enables `bouncer approve PATH --sha256 HASH` for review findings. Approvals are scoped to both the digest and engine version. Turn this off to stop honoring CLI approvals. Delete the corresponding file in `~/.bouncer/reviews` to revoke it permanently.

Review exceptions apply to covered hooks and managed installs. Raw scans and the watcher continue to show findings so an exception is visible during an audit. Approvals cannot waive a block, an incomplete scan or a high-risk partner result. Project files cannot supply policy. Configuration changes take effect on subsequent checks.

## Public source handling

`preview` and `install` accept a local Skill directory, a path to its manifest, a skills.sh URL, `gh:OWNER/REPO/SKILL`, a GitHub tree or manifest URL, or a GitHub repository URL for a root-level Skill. A public fetch uses GitHub's anonymous codeload endpoint. It requires one unambiguous directory named for the slug or the exact folder identified by the URL. For repository roots the repository name is used as the slug. Branch names with slashes and private remotes are outside the public parser. Scan a local copy instead.

`bouncer audit OWNER/REPO/SKILL` checks a public repository through GitHub's API before contacting skills.sh. It reports reputation only. It exits 0 for unflagged assessments, 1 for warning or high risk, and 2 if reputation is unknown. Provider summaries are discarded. Warnings are visible but do not independently stop a managed install. A partner status of `fail` or a high/critical risk level does.

The [skills.sh API](https://www.skills.sh/docs/api) may require authentication. If available, a Vercel OIDC token can be supplied through `BOUNCER_VERCEL_OIDC_TOKEN`. Only the skills.sh audit request receives it. Bouncer does not use Git credentials, resolve remote URLs from local Skills or infer public identities from local folder names. A private Skill should always be passed as a local path.

## Local state and performance

`BOUNCER_HOME` changes the default `~/.bouncer` directory. Bouncer expects a private, user-owned directory with mode 0700. It stores the config, original agent settings in `backups/`, content-addressed reports in `reports/`, opt-in approvals in `reviews/`, a watcher lock and the latest `watch.json` inventory. Settings backups can contain sensitive configuration. Do not share the state directory. Scan reports include relative file names and fixed rule titles. They do not include source snippets. The watcher journal contains absolute paths.

The CLI hashes the entire snapshot before accepting a cached report. Errors reading a cached result cause fresh analysis. Use `--no-cache` to bypass report caching. The managed installer always scans from scratch. Issuing a manual scan does not replace the watcher's own inventory. Reports persist until deleted. You can remove the contents of `reports/` while the watcher is stopped.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| Codex hooks show up but do not run | Trust the exact Bouncer commands in `/hooks` and check whether hooks are enabled. |
| Hooks use a previous binary | Run `bouncer hooks install` from the intended installation. Restart the agent. |
| A Skill is flagged | Run `bouncer inspect PATH`, review the indicated file and the rest of the Skill, then remove it or approve the exact reviewed snapshot if appropriate. |
| Watcher stopped | Run `bouncer service print` to inspect the unit. Use `bouncer watch` in the foreground to see errors. |
| No user service manager | Run `bouncer init --no-service` and start `bouncer watch` in a terminal. |
| A monitored path is missing | Check `bouncer status --json` for active roots. Rerun `bouncer init` after installing a new agent. |
| Settings cannot be parsed | Settings must be regular files with strict JSON. Inspect them locally. Bouncer refuses links and malformed JSON. |

### Rollback

Run `bouncer uninstall` while the binary is still present. This removes managed shell blocks and hook commands and stops and unregisters the per-user service. It leaves Skills, local state and unrelated hook entries alone. Use `bouncer hooks remove --agent claude` or `bouncer hooks remove --agent codex` for just one integration. To restore exact original bytes, compare the matching backup with current settings and preserve any subsequent edits before restoring. The macOS job is `dev.getbouncer.watch` and the Linux user unit is `bouncer-watch.service`.
