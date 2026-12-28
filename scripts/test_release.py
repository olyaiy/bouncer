"""Offline tests for the release and Homebrew publication gates."""

import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import release

TAG = "v0.1.0"
SHA = "b" * 40
MAC = "a" * 64
LINUX = "c" * 64


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.formula = self.root / "Formula/bouncer.rb"
        self.archives = {
            f"bouncer-{TAG}-{target}.tar.gz": target.encode()
            for target in release.TARGETS.values()
        }
        self.manifest = "".join(
            f"{hashlib.sha256(data).hexdigest()}  {name}\n"
            for name, data in self.archives.items()
        ).encode()
        self.draft = {
            "tagName": TAG,
            "databaseId": 123,
            "isDraft": True,
            "isPrerelease": False,
            "assets": [{"name": n} for n in [*self.archives, "SHA256SUMS"]],
        }
        self.public = dict(self.draft, isDraft=False)
        self.verified = []
        self.output = self.root / "outputs"

    def simulate(self, args, check):
        self.assertTrue(check)
        if args[1:3] == ["release", "download"]:
            path = Path(args[args.index("--dir") + 1])
            (path / "SHA256SUMS").write_bytes(self.manifest)
            for name, data in self.archives.items():
                (path / name).write_bytes(data)
        elif args[1:3] == ["attestation", "verify"]:
            self.assertIn("--deny-self-hosted-runners", args)
            for key, val in [
                ("--source-ref", "refs/tags/" + TAG),
                ("--source-digest", SHA),
                ("--repo", "olyaiy/bouncer"),
                ("--signer-workflow", "olyaiy/bouncer/.github/workflows/release.yml"),
            ]:
                self.assertEqual(args[args.index(key) + 1], val)
            self.verified.append(Path(args[3]).name)
        elif args[1:3] == ["release", "edit"]:
            self.assertEqual(len(self.verified), 3)
            self.assertIn("--draft=false", args)
        else:
            self.fail(args)

    def test_approved_publication_and_recovery(self):
        run = '{"workflow_runs":[{"head_branch":"v0.1.0","head_sha":"' + SHA + '"}]}'
        with (
            patch.dict(
                os.environ, {"GITHUB_OUTPUT": str(self.output), "BUILD_SHA": SHA}
            ),
            patch.object(release, "output", side_effect=[SHA, run, "[]"] * 2),
            patch.object(
                release,
                "read_release",
                side_effect=[self.draft, self.public, self.public],
            ),
            patch.object(subprocess, "run", side_effect=self.simulate) as calls,
        ):
            release.publish(TAG)
            self.assertEqual(len(self.verified), 6)
            self.assertIn("tag=v0.1.0", self.output.read_text())
            self.output.unlink()
            release.publish(TAG)
            self.assertEqual(len(self.verified), 9)
            self.assertEqual(
                sum(c.args[0][2] == "edit" for c in calls.call_args_list), 1
            )

    def test_missing_extra_or_untrusted_assets(self):
        with patch.object(subprocess, "run", side_effect=self.simulate) as calls:
            for assets in (
                self.draft["assets"][1:],
                self.draft["assets"] + [{"name": "extra"}],
            ):
                with self.assertRaises(ValueError):
                    release.verify_assets(TAG, SHA, dict(self.draft, assets=assets))
            calls.assert_not_called()
            self.manifest = self.manifest.replace(b"  ", b" /")
            with self.assertRaisesRegex(ValueError, "Checksum"):
                release.verify_assets(TAG, SHA, self.draft)

            def reject_attestation(args, check):
                if args[1] == "attestation":
                    raise subprocess.CalledProcessError(1, args)
                self.simulate(args, check)

            calls.side_effect = reject_attestation
            with self.assertRaises(subprocess.CalledProcessError):
                release.verify_assets(TAG, SHA, self.draft)

    def test_moved_tag_failed_build_and_downgrade_stop_before_download(self):
        run = '{"workflow_runs":[{"head_branch":"v0.1.0","head_sha":"' + SHA + '"}]}'
        with patch.object(subprocess, "run") as calls:
            for build, outputs in [
                ("d" * 40, [SHA]),
                (SHA, [SHA, '{"workflow_runs":[]}']),
                (SHA, [SHA, run, '[{"tagName":"v0.2.0"}]']),
            ]:
                with (
                    patch.dict(os.environ, {"BUILD_SHA": build}),
                    patch.object(release, "output", side_effect=outputs),
                    self.assertRaises(ValueError),
                ):
                    release.publish(TAG)
            calls.assert_not_called()

    def test_reject_invalid_values_before_writing_to_tap(self):
        for tag in [
            "v1",
            "v1.0.0-rc",
            "v1.00.1",
            "v1.0.0\n",
            "../escape",
            "v1.2.3; echo bad",
        ]:
            with self.assertRaises(ValueError):
                release.update_formula(self.formula, tag, MAC, LINUX)
        with self.assertRaises(ValueError):
            release.update_formula(self.formula, TAG, MAC, LINUX + "\n")
        self.assertFalse(self.formula.exists())

    def test_idempotent_upgrades_and_no_replacements(self):
        for tag in [TAG, TAG, "v0.2.0", "v0.10.0"]:
            release.update_formula(self.formula, tag, MAC, LINUX)
        expected = self.formula.read_text()
        self.assertIn('version "0.10.0"', expected)
        self.assertIn(MAC, expected.split("on_linux")[0])
        self.assertIn(LINUX, expected.split("on_linux")[1])
        for tag in ("v0.2.0", "v0.10.0"):
            with self.assertRaises(ValueError):
                release.update_formula(self.formula, tag, "f" * 64, LINUX)
        self.assertEqual(self.formula.read_text(), expected)

    def test_release_command_against_disposable_remote(self):
        remote = self.root / "origin.git"
        work = self.root / "test"
        work.mkdir()
        env = dict(
            os.environ,
            GIT_AUTHOR_NAME="Test",
            GIT_AUTHOR_EMAIL="test@example.invalid",
            GIT_COMMITTER_NAME="Test",
            GIT_COMMITTER_EMAIL="test@example.invalid",
            GIT_CONFIG_GLOBAL=os.devnull,
            GIT_CONFIG_NOSYSTEM="1",
            PYTHONDONTWRITEBYTECODE="1",
        )

        def run(*args, check=True):
            return subprocess.run(
                args, cwd=work, env=env, check=check, text=True, capture_output=True
            )

        run("git", "init", "--bare", "-b", "main", remote)
        run("git", "init", "-b", "main")
        run("git", "remote", "add", "origin", remote)
        (work / "scripts").mkdir()
        for script in ("release.py", "tag.py"):
            shutil.copyfile(release.SCRIPTS / script, work / "scripts" / script)
        for path in ("Cargo.toml", "Cargo.lock"):
            (work / path).write_text('name = "bouncer-cli"\nversion = "0.1.0"\n')
        run("git", "add", ".")
        run("git", "commit", "-m", "Seed")
        run("git", "push", "origin", "main")
        cmd = (sys.executable, "scripts/tag.py", "v0.1.1")
        (work / "untracked").touch()
        self.assertNotEqual(run(*cmd, check=False).returncode, 0)
        (work / "untracked").unlink()
        result = run(*cmd, check=False)
        self.assertEqual(result.returncode, 0, result.stderr)
        refs = run(
            "git", "ls-remote", "origin", "refs/heads/main", "refs/tags/v0.1.1"
        ).stdout
        self.assertEqual(refs.count(run("git", "rev-parse", "HEAD").stdout.strip()), 2)
        for name in ("Cargo.toml", "Cargo.lock"):
            self.assertIn('version = "0.1.1"', (work / name).read_text())
        self.assertNotEqual(run(*cmd, check=False).returncode, 0)
        self.assertFalse(run("git", "status", "--porcelain").stdout)


if __name__ == "__main__":
    unittest.main()
