"""Run the inventory against real Git objects in an isolated repository."""

import os
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase

import upstream_delta


class Inventory(TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.git("init", "--quiet")
        self.git("config", "user.name", "Fixture")
        self.git("config", "user.email", "fixture@example.invalid")
        self.git("config", "commit.gpgSign", "false")
        self.git("config", "core.hooksPath", os.devnull)
        (self.root / "source").mkdir()
        self.processor = self.root / "source/PluginProcessor.cpp"
        self.processor.write_text("initial\n")
        (self.root / "source/AirwindowsUI.h").write_text("old\n")
        self.base = self.commit("base")

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.root, text=True).strip()

    def commit(self, name):
        self.git("add", ".")
        self.git("commit", "--quiet", "-m", name)
        return self.git("rev-parse", "HEAD")

    def inventory(self, *args):
        return subprocess.run(
            [sys.executable, "-B", upstream_delta.__file__, *args],
            cwd=self.root,
            text=True,
            capture_output=True,
            check=False,
        )

    def test_all_paths_and_unstaged_data(self):
        self.processor.write_text("changed\n")
        (self.root / "source/AirwindowsUI.h").unlink()
        (self.root / "source/PluginEditor.cpp").touch()
        (self.root / "new file.md").touch()
        (self.root / "VERSION").touch()
        candidate = self.commit("changes")
        self.processor.write_text("local edits")
        before = self.git("status", "--porcelain")
        result = self.inventory(self.base, candidate)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(f"{self.base} -> {candidate}", result.stdout)
        self.assertIn("M\t'source/PluginProcessor.cpp'\tmeter/src/analyzer.rs", result.stdout)
        self.assertIn("D\t'source/AirwindowsUI.h'\tmeter/src/score.rs", result.stdout)
        self.assertIn("A\t'source/PluginEditor.cpp'\teditor/src/view.rs", result.stdout)
        self.assertIn("'new file.md'\tCredits", result.stdout)
        self.assertIn("'VERSION'\tVersion", result.stdout)
        self.assertIn("5 changed paths", result.stdout)
        self.assertEqual(self.git("status", "--porcelain"), before)
        self.assertEqual(self.processor.read_text(), "local edits")
        self.assertEqual(self.git("rev-parse", "HEAD"), candidate)

    def test_empty_range_and_unresolvable_revisions(self):
        result = self.inventory("HEAD", self.base)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("0 changed paths", result.stdout)
        self.assertNotEqual(self.inventory(self.base, "missing").returncode, 0)
        self.assertNotEqual(self.inventory("--", "--help", self.base).returncode, 0)
