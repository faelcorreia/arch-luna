"""Version bump brake (stdlib only, no network).

Every push to main publishes the Release for tag v<VERSION>, so a merge that forgets the bump would
try to release an existing version. The workflow (.github/workflows/iso.yml) is the real brake, since
it also sees tags the clone has not fetched; this test catches the same mistake locally, using only
the tags already in the checkout.

Run from the repo root: python3 -m unittest tests/test_version.py -v
"""

import re
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SEMVER = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+$")


def git(*args):
    return subprocess.run(["git", "-C", str(ROOT), *args], capture_output=True, text=True)


class VersionTest(unittest.TestCase):
    def test_version_is_semver(self):
        raw = (ROOT / "VERSION").read_text(encoding="utf-8")
        self.assertEqual(raw.strip().count("\n"), 0, "VERSION must be a single line")
        self.assertRegex(
            raw.strip(), SEMVER, "VERSION must be MAJOR.MINOR.PATCH, without the v"
        )

    def test_merge_to_main_bumps_the_version(self):
        """On main, a VERSION whose tag already exists was released: the merge needs a bump."""
        version = (ROOT / "VERSION").read_text(encoding="utf-8").strip()
        tag = "v" + version

        if git("rev-parse", "--is-inside-work-tree").returncode != 0:
            self.skipTest("not a git checkout: the local tags are not available")

        branch = git("symbolic-ref", "--short", "-q", "HEAD").stdout.strip()
        if branch != "main":
            # Feature branches still carry the old VERSION; the bump happens in the merge commit.
            self.skipTest("only main is checked; feature branches bump on merge")

        tags = git("tag", "--list", tag)
        if tags.returncode != 0:
            self.skipTest("git tags are not available")
        if tags.stdout.strip() == "":
            # A fresh clone only learns about a new tag with "git fetch --tags"; the workflow has it.
            self.skipTest(f"tag {tag} not in this clone: nothing to compare")

        tagged = git("rev-list", "-n", "1", tag).stdout.strip()
        head = git("rev-parse", "HEAD").stdout.strip()
        if tagged == head:
            self.skipTest(f"{tag} points at HEAD: this commit is the release")

        self.fail(f"bump the version in VERSION ({tag} already released)")


if __name__ == "__main__":
    unittest.main()
