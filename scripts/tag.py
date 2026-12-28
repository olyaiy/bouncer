"""Bump Bouncer's package version and push main and its release tag together."""

import os
import re
import subprocess
import sys
from pathlib import Path

from release import check, output, version

FILES = (Path("Cargo.toml"), Path("Cargo.lock"))
PACKAGE = re.compile(r'^name = "bouncer-cli"\nversion = "([^"]+)"$', re.MULTILINE)


def tag_release(tag):
    target = version(tag)
    check(output("git", "branch", "--show-current") == "main", "Switch to main first")
    check(
        not output("git", "status", "--porcelain"), "Commit or stash your changes first"
    )
    check(not output("git", "tag", "--list", tag), f"{tag} already exists locally")
    remote = output("git", "ls-remote", "origin", "refs/heads/main", f"refs/tags/{tag}")
    check(
        remote == output("git", "rev-parse", "HEAD") + "\trefs/heads/main",
        "Sync main with origin and check that the tag is unused",
    )

    # Change only the root package. Never resolve new dependencies at release time.
    originals = [path.read_text() for path in FILES]
    versions = [PACKAGE.findall(text) for text in originals]
    check(
        len(versions[0]) == 1 and versions[0] == versions[1], "Cargo versions disagree"
    )
    check(target > version("v" + versions[0][0]), "Choose a newer version")
    for path, text in zip(FILES, originals):
        path.write_text(
            PACKAGE.sub(f'name = "bouncer-cli"\nversion = "{tag[1:]}"', text)
        )
    subprocess.run(["git", "commit", "-m", f"Release {tag}", "--", *FILES], check=True)
    subprocess.run(["git", "tag", tag, "HEAD"], check=True)
    subprocess.run(
        [
            "git",
            "push",
            "--atomic",
            "origin",
            "HEAD:refs/heads/main",
            f"refs/tags/{tag}",
        ],
        check=True,
    )


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: python3 scripts/tag.py vX.Y.Z")
    os.chdir(Path(__file__).resolve().parent.parent)
    try:
        tag_release(sys.argv[1])
    except ValueError as error:
        sys.exit(str(error))
