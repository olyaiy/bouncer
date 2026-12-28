#!/usr/bin/env bash
# Build a native, self-contained release archive. Never installs hooks.
set -euo pipefail
cd "$(dirname "$0")/.."
target=$(rustc -vV | sed -n 's/^host: //p')
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
test -n "$target" && test -n "$version"
if [[ -n "${GITHUB_REF_NAME:-}" && "${GITHUB_REF_TYPE:-}" == tag && "$GITHUB_REF_NAME" != "v$version" ]]; then
  echo "Tag does not match Cargo.toml" >&2
  exit 1
fi
cargo build --release --locked
mkdir -p dist
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
name="bouncer-v$version-$target"
stage="$work/$name"
mkdir "$stage"
cp "${CARGO_TARGET_DIR:-target}/release/bouncer" "$stage/bouncer"
cp LICENSE README.md SECURITY.md "$stage/"
cp -R docs data "$stage/"
cargo about generate --locked --offline --target "$target" -o "$stage/THIRD-PARTY-NOTICES.txt" scripts/notices.hbs
grep -q 'skillguard ' "$stage/THIRD-PARTY-NOTICES.txt"
"$stage/bouncer" --version
COPYFILE_DISABLE=1 tar -C "$work" -czf "dist/$name.tar.gz" "$name"
echo "Built dist/$name.tar.gz"
