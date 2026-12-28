# Operating Bouncer

## First use and upgrades

Run `bouncer init` as your ordinary user. Use `--agent claude` and/or `--agent codex` to select integrations explicitly. Otherwise Bouncer detects existing agent configuration directories. `--no-hooks` skips agent changes. `--no-service` skips service registration. Neither flag turns off an existing integration.

To upgrade through Homebrew, run `brew update` and `brew upgrade olyaiy/tap/bouncer`. For a source installation, rerun the Cargo install command with the new commit. Run `bouncer init` from the new binary to update paths and restart the watcher. Restart your agents and review any new hook definitions. A nonzero exit after setup may indicate a finding during the initial inventory. Check `bouncer status` before assuming setup failed.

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

Run `bouncer uninstall` while the binary is still present. This removes managed hook commands and stops and unregisters the per-user service. It leaves Skills, local state and unrelated hook entries alone. Use `bouncer hooks remove --agent claude` or `bouncer hooks remove --agent codex` for just one integration. To restore exact original bytes, compare the matching backup with current settings and preserve any subsequent edits before restoring. The macOS job is `dev.getbouncer.watch` and the Linux user unit is `bouncer-watch.service`.
