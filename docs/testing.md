# Verification and performance

## Local checks

Use the stable Rust toolchain on macOS or Linux. The integration tests use disposable homes and never register a login service.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
python3 scripts/benchmark.py
```

The tests cover detection and policy, unreadable files, duplicate archive entries, linked Skills, actual filesystem events, cache invalidation, exact-hash installs, settings preservation and hook response formats. All detection fixtures are inert text or synthetic bytes. No sample is executed as a Skill.

To test the actual host CLIs, install Claude Code and Codex, then run the following command.

```sh
python3 scripts/host_smoke.py target/release/bouncer
```

The harness starts a local HTTP stub, uses temporary homes with only its own hooks and sets no live API credentials. In the disposable Codex invocation only, the test authorizes its own test hook for that process. No persistent trust settings are written. Blocked direct invocations must stop before any model request. Clean controls must reach the stub, which deliberately returns an error. For a Claude model-initiated Skill call and a Codex shell read, synthetic streaming tool requests must yield the Bouncer denial without disclosing the canary in the Skill body.

The harness also issues an inert local `npx skills add` from each agent and checks both an allowed copy and a refusal. It uses disposable project directories and a fake npx executable to detect missed rewrites.

The smoke test ran on Claude Code 2.1.358 and Codex CLI 0.180.0. Repeat it when either host changes its event contract. The synthetic CLI tests do not cover all desktop integrations or agent versions.

## Reproducible measurements

One release-build run on macOS arm64 with Rust 1.100.0 used 100 synthetic Skills of 12 files each, approximately 42 KB per Skill. The harness times a new CLI process for each operation. The first inventory starts with an empty Bouncer report cache. The OS filesystem cache may be warm. Measurements do not include a host's own hook overhead or network requests.

| Operation | Median of 30 runs | 95th percentile |
| --- | ---: | ---: |
| One local Skill, cache disabled | 11.97 ms | 13.35 ms |
| One local Skill, cached | 4.59 ms | 5.53 ms |
| Unrelated Bash hook | 4.08 ms | 4.81 ms |
| Cached Claude Skill hook | 4.42 ms | 5.40 ms |
| Repeat inventory of 100 Skills | 36.26 ms | 38.11 ms |

The first inventory took 197 ms. The watcher used 7 MiB of resident memory after startup with a warm report cache. No CPU time was measurable at the resolution of `ps` during a three-second idle sample. A single edit produced an alert in 159 ms, including debounce time. Memory and latency grow with the size and complexity of real Skills. These results describe one workload, not detection accuracy or a performance guarantee.

## Dependency and release checks

Run `cargo audit` and `cargo deny check` after dependency changes. When changing rules or dependencies that affect verdicts, update the engine identity in `src/scan.rs` so old reports and CLI approvals are not reused. Update `Cargo.lock` deliberately.

To build an archive, install cargo-about 0.9.3 with its CLI feature and run `cargo fetch --locked`, then `scripts/package.sh`. On a supported release host, run `scripts/smoke-package.sh PATH_TO_ARCHIVE` with Bash, jq and the native build tools installed. It extracts and executes the binary, checks the architecture and notices and tests both an allowed and a denied installation in a temporary home. Only run it on your own build or a verified archive.

## Publishing a release

On a clean, synced `main` checkout, run `python3 scripts/tag.py v0.1.1` with the desired next version. This updates only Bouncer's package version in `Cargo.toml` and `Cargo.lock`, commits it and pushes main and the matching tag atomically. This starts a public release. An optional `docs/releases/v0.1.1.md` committed beforehand supplies custom notes. Without one, GitHub generates them.

If you already bumped both Cargo files, just push the matching stable `vX.Y.Z` tag on the reviewed commit. Both paths start the same process.

1. [Release](../.github/workflows/release.yml) checks dependencies, formatting and lint, runs the tests, builds both native packages and tests the extracted binaries. It signs the two archives and `SHA256SUMS` with GitHub build attestations, verifies the bundle and creates a draft. A manual dispatch of Release only runs the build checks.
2. [Publish](../.github/workflows/publish.yml) runs from main after the tagged build succeeds. It confirms the successful build for the tag and commit, downloads the draft and verifies all three attestations against the workflow, tag, commit and hosted runner policy. It checks both hashes before publishing, then verifies the public downloads again. The publisher never executes a downloaded binary.
3. A separate job uses the verified hashes to update [olyaiy/homebrew-tap](https://github.com/olyaiy/homebrew-tap). The `homebrew` environment accepts only the main branch. Its `HOMEBREW_TAP_DEPLOY_KEY` is a write-enabled key scoped to the tap. The formula writer rejects downgrades and changed files for an existing version.

If GitHub cannot assign a hosted runner, Publish can retry that job up to the fifth attempt. It does not retry failed tests or a user-canceled workflow. For a transient publication failure, rerun the failed job or run `gh workflow run publish.yml --ref main -f tag=vX.Y.Z` for an existing draft or release. This repeats verification and can repair a missed tap update without rebuilding or publishing a second release. Never move a published tag.

Run `python3 scripts/test_release.py` for offline checks of release policy and formula updates.
