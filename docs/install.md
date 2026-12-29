# Install Bouncer

## Homebrew

Use Homebrew on Apple Silicon macOS or x86-64 Linux with glibc 2.34 or newer. The tap installs the prebuilt executable without a Rust compiler.

```sh
brew install olyaiy/tap/bouncer && bouncer init
bouncer status
```

The [tap](https://github.com/olyaiy/homebrew-tap) pins the SHA-256 of each archive. The publisher verifies the GitHub attestations before updating those pins. Homebrew checks the selected archive against the formula. The second command detects agents, configures hooks and the shell integration, scans your Skills and starts the watcher. Open a new terminal and restart your agents. Codex requires explicit hook trust in `/hooks`.

To update an existing Homebrew install, run `brew update` and `brew upgrade olyaiy/tap/bouncer`. Rerun `bouncer init` to refresh the shell, hooks and watcher, then restart your agents. If you installed an earlier copy by another method, use `command -v bouncer` to check which binary is first on PATH.

## Build from source

Install the [exact v0.2.0 source](https://github.com/olyaiy/bouncer/tree/9cb6ccf7137fc2016da79d2643c00c67b25f0e68) that [passed CI](https://github.com/olyaiy/bouncer/actions/runs/52635123458). Cargo builds it locally with the project's dependency lockfile. You'll need stable [Rust and Cargo](https://rustup.rs/) plus Xcode Command Line Tools on macOS or a C compiler and CMake on Linux.

```sh
cargo install --git https://github.com/olyaiy/bouncer --rev 9cb6ccf7137fc2016da79d2643c00c67b25f0e68 --locked bouncer-cli
```

## Download and verify

This example pins the tag and commit for [v0.2.0](https://github.com/olyaiy/bouncer/releases/tag/v0.2.0). For another release, update both values after reviewing its source.

Use a current [GitHub CLI](https://cli.github.com/) signed in with `gh auth login`. This Bash command selects the native archive, checks the GitHub Actions provenance of both files and verifies the checksum before extraction. It stops if `~/.local/bin/bouncer` already exists. It does not enable hooks or start a service.

```sh
bash <<'BOUNCER'
set -eu
repo=olyaiy/bouncer
tag=v0.2.0
sha=9cb6ccf7137fc2016da79d2643c00c67b25f0e68
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
  *) echo "No binary for this platform. See the source build." >&2; exit 1 ;;
esac
dest="$HOME/.local/bin/bouncer"
if [[ -e "$dest" || -L "$dest" ]]; then
  echo "$dest already exists. Check your current installation." >&2
  exit 1
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
name="bouncer-$tag-$target"
gh release download "$tag" --repo "$repo" -p "$name.tar.gz" -p SHA256SUMS
for asset in "$name.tar.gz" SHA256SUMS; do
  gh attestation verify "$asset" --repo "$repo" --deny-self-hosted-runners \
    --signer-workflow "$repo/.github/workflows/release.yml" --source-ref "refs/tags/$tag" \
    --source-digest "$sha"
done
if [[ "$target" == aarch64-apple-darwin ]]; then
  shasum -a 256 --check --strict --ignore-missing SHA256SUMS
else
  sha256sum --check --strict --ignore-missing SHA256SUMS
fi
tar -xzf "$name.tar.gz"
"$name/bouncer" --version
mkdir -p "$HOME/.local/bin"
install -m 0755 "$name/bouncer" "$dest"
echo "Installed $dest"
BOUNCER
```

If verification fails, stop and check the [release provenance](../SECURITY.md#release-verification). The macOS build has an ad hoc signature and has not been notarized by Apple. If macOS prevents it from running, you can [build from source](#build-from-source).

## Try it or enable protection

For the manual download only, add `~/.local/bin` to PATH if needed. For a one-time scan without changing your agents or starting a service, run the following command.

```sh
bouncer scan --no-cache
```

To configure supported agents and the login watcher, run `bouncer init`, then `bouncer status`. Restart Claude Code and Codex. In `/hooks`, confirm Claude Code loaded the handlers and review and trust the Bouncer commands in Codex. See [coverage](coverage.md) for what each host can enforce.

To remove the integration, run `bouncer uninstall` before removing the binary. Your Skills and backups stay in place. See [operations](operations.md) for details.
