# Security

Bouncer is a best-effort local scanner. A successful scan is not a safety guarantee. The [coverage matrix](docs/coverage.md) and [design notes](docs/design.md) describe the enforcement boundary, supported paths and known limits.

## Report a security issue

Use [GitHub private vulnerability reporting](https://github.com/olyaiy/bouncer/security/advisories/new) when available. If private reporting is unavailable, open a public issue asking for a private reporting channel without posting sensitive details.

Include the Bouncer version, OS, agent version, installation path, expected decision, observed decision and a minimal inert reproduction. Do not upload real malware, account secrets, private agent configuration, full reports from private projects or the Bouncer state directory.

## Security assumptions

- Trust the operating system, Bouncer binary and user-owned settings, approval files and report cache. A process running with the same privileges can tamper with all of them.
- Use a fresh local scan with `--no-cache` when verifying a report. Use a hash-pinned managed install when selecting a particular version. The scanner does not execute any Skill code.
- A trusted host must actually run and honor a hook. A hook error, timeout, disabled hook or unrecognized access path may permit access. A separate watcher cannot undo an action.
- Avoid granting an untrusted agent broad filesystem access, credentials or privileged shell permissions. Run unfamiliar code in an isolated environment.

## Release verification

The [source install](docs/install.md#build-from-source) pins a full commit ID and uses the checked-in dependency lockfile. Review that commit before building if you need to audit the code. A local build relies on your toolchain and does not carry a GitHub build attestation.

For published binaries, follow the [verification instructions](docs/install.md#download-and-verify) to check both the archive and `SHA256SUMS` against the repository, release workflow, tag and commit before extraction. A valid attestation identifies the GitHub build workflow. It does not establish the safety of the source code or provide macOS Developer ID signing and notarization.
