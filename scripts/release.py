"""Verify a tagged GitHub draft and publish its exact bytes to GitHub and Homebrew."""

import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = "olyaiy/bouncer"
TARGETS = {"macos": "aarch64-apple-darwin", "linux": "x86_64-unknown-linux-gnu"}
SCRIPTS = Path(__file__).resolve().parent


def check(condition, message):
    if not condition:
        raise ValueError(message)


def version(tag):
    check(
        re.fullmatch(r"v(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", tag),
        "Expected a stable vX.Y.Z tag",
    )
    return tuple(map(int, tag[1:].split(".")))


def output(*cmd):
    return subprocess.check_output(cmd, text=True).strip()


def read_release(tag):
    return json.loads(
        output(
            "gh",
            "release",
            "view",
            tag,
            "--repo",
            REPO,
            "--json",
            "databaseId,tagName,isDraft,isPrerelease,assets",
        )
    )


def verify_assets(tag, sha, release):
    """Treat downloaded assets as data. Never unpack them or execute their contents."""
    names = {key: f"bouncer-{tag}-{target}.tar.gz" for key, target in TARGETS.items()}
    expected = [*names.values(), "SHA256SUMS"]
    check(
        release["tagName"] == tag and not release["isPrerelease"], "Unexpected release"
    )
    check(
        sorted(a["name"] for a in release["assets"]) == sorted(expected),
        "Expected exactly two archives and SHA256SUMS",
    )
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        subprocess.run(
            [
                "gh",
                "release",
                "download",
                tag,
                "--repo",
                REPO,
                "--dir",
                tmp,
                *[arg for name in expected for arg in ("--pattern", name)],
            ],
            check=True,
        )
        for name in expected:
            subprocess.run(
                [
                    "gh",
                    "attestation",
                    "verify",
                    root / name,
                    "--repo",
                    REPO,
                    "--signer-workflow",
                    f"{REPO}/.github/workflows/release.yml",
                    "--source-ref",
                    f"refs/tags/{tag}",
                    "--source-digest",
                    sha,
                    "--deny-self-hosted-runners",
                ],
                check=True,
            )
        hashes = {
            os_name: hashlib.sha256((root / name).read_bytes()).hexdigest()
            for os_name, name in names.items()
        }
        manifest = "".join(f"{hashes[key]}  {name}\n" for key, name in names.items())
        check(
            (root / "SHA256SUMS").read_bytes() == manifest.encode(), "Checksum mismatch"
        )
        return hashes


def publish(tag):
    current = version(tag)
    sha = output("git", "rev-parse", "--verify", f"refs/tags/{tag}^{{commit}}")
    check(re.fullmatch("[0-9a-f]{40}", sha), "Missing tag commit")
    if os.environ.get("BUILD_SHA"):
        check(sha == os.environ["BUILD_SHA"], "Tag moved since the build")
    # Manual recovery must pass the same checks as an automatic publication.
    runs = json.loads(
        output(
            "gh",
            "api",
            f"repos/{REPO}/actions/workflows/release.yml/runs"
            f"?event=push&head_sha={sha}&status=success",
        )
    )["workflow_runs"]
    check(
        any(run["head_branch"] == tag and run["head_sha"] == sha for run in runs),
        "No successful release build for this tag and commit",
    )
    stable = json.loads(
        output(
            "gh",
            "release",
            "list",
            "--repo",
            REPO,
            "--exclude-drafts",
            "--exclude-pre-releases",
            "--json",
            "tagName",
        )
    )
    check(all(version(r["tagName"]) <= current for r in stable), "Refusing a downgrade")

    release = read_release(tag)
    hashes = verify_assets(tag, sha, release)
    if release["isDraft"]:
        notes = SCRIPTS.parent / "docs/releases" / f"{tag}.md"
        flags = ["--notes-file", notes] if notes.is_file() else []
        subprocess.run(
            [
                "gh",
                "release",
                "edit",
                tag,
                "--repo",
                REPO,
                "--verify-tag",
                "--draft=false",
                "--latest",
                *flags,
            ],
            check=True,
        )
        public = read_release(tag)
        check(
            not public["isDraft"] and public["databaseId"] == release["databaseId"],
            "Publication did not return the same release",
        )
        check(verify_assets(tag, sha, public) == hashes, "Public archives changed")

    with Path(os.environ["GITHUB_OUTPUT"]).open("a") as out:
        print(f"tag={tag}", file=out)
        for key, digest in hashes.items():
            print(f"{key}={digest}", file=out)


def update_formula(path, tag, macos, linux):
    new = version(tag)
    for digest in (macos, linux):
        check(re.fullmatch("[0-9a-f]{64}", digest), "Invalid SHA-256")
    body = (SCRIPTS / "bouncer.rb.in").read_text()
    body = (
        body.replace("@VERSION@", tag[1:])
        .replace("@MACOS@", macos)
        .replace("@LINUX@", linux)
    )
    check(not path.is_symlink() and not path.parent.is_symlink(), "Unexpected tap link")
    if path.exists():
        previous = path.read_text()
        match = re.search(r'^  version "([^"]+)"$', previous, flags=re.MULTILINE)
        check(match, "Missing existing formula version")
        old = version("v" + match[1])
        check(new >= old, "Refusing a tap downgrade")
        if new == old:
            check(previous == body, "Refusing to replace an existing version")
            return
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(body)


if __name__ == "__main__":
    if sys.argv[1:] == ["publish"]:
        publish(os.environ["TAG"])
    elif sys.argv[1:] == ["formula"]:
        update_formula(
            Path("tap/Formula/bouncer.rb"),
            os.environ["TAG"],
            os.environ["MACOS_SHA"],
            os.environ["LINUX_SHA"],
        )
    else:
        sys.exit("Usage: release.py publish | formula")
