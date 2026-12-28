# Install Bouncer v0.1.0

The [release](https://github.com/olyaiy/bouncer/releases/tag/v0.1.0) includes native binaries for Apple Silicon macOS and Linux x86-64 with glibc. For other architectures, see the [source build](../README.md#get-started).

## Download and verify

Use a current [GitHub CLI](https://cli.github.com/) signed in with `gh auth login`. This Bash command selects the native archive, checks the GitHub Actions provenance of both files and verifies the checksum before extraction. It stops if `~/.local/bin/bouncer` already exists. It does not enable hooks or start a service.

```sh
bash <<'BOUNCER'
set -eu
repo=olyaiy/bouncer
tag=v0.1.0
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
    --signer-workflow "$repo/.github/workflows/release.yml" --source-ref "refs/tags/$tag"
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

If verification fails, stop and check the [release provenance](../SECURITY.md#release-verification). The macOS build has an ad hoc signature and has not been notarized by Apple. If macOS prevents it from running, you can [build from source](../README.md#get-started).

## Try it or enable protection

Add `~/.local/bin` to your shell's PATH if necessary. The following commands update just this terminal and run a one-time scan without a cache.

```sh
export PATH="$HOME/.local/bin:$PATH"
bouncer scan --no-cache
```

To configure supported agents and the login watcher, run `bouncer init`, then `bouncer status`. Restart Claude Code and Codex. In `/hooks`, confirm Claude Code loaded the handlers and review and trust the Bouncer commands in Codex. See [coverage](coverage.md) for what each host can enforce.

To remove the integration, run `bouncer uninstall` before removing the binary. Your Skills and backups stay in place. See [operations](operations.md) for details.
