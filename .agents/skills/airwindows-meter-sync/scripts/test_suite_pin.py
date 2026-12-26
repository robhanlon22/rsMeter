"""Exercise the workspace pin and offline sync checks without fetching either upstream."""

import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase

import suite_pin

BASE = "a" * 40
NEXT = "b" * 40
SUITE = suite_pin.SUITE


class SuitePin(TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.manifest = self.root / "Cargo.toml"
        self.lock = self.root / "Cargo.lock"
        self.manifest.write_text(f"""[workspace.dependencies]
airwindows-gpui = {{ git = "{SUITE}", rev = "{BASE}" }}
airwindows-build = {{ git = "{SUITE}", rev = "{BASE}" }}
rs-meter = {{ path = "meter" }}
""")
        self.lock.write_text(
            '[[package]]\nname = "rs-meter"\n'
            + "".join(
                f'[[package]]\nname = "{name}"\nsource = "git+{SUITE}?rev={BASE}#{BASE}"\n'
                for name in ("airwindows-baseview", "airwindows-gpui", "airwindows-build")
            )
        )

    def test_workspace(self):
        suite_pin.suite_pin(Path(__file__).resolve().parents[4])

    def test_check_before_and_after_update(self):
        command = [sys.executable, "-B", suite_pin.__file__, "--expect", NEXT]
        result = subprocess.run(command, cwd=self.root, text=True, capture_output=True, check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(BASE, result.stderr)
        self.assertEqual(suite_pin.suite_pin(self.root), BASE)
        for path in (self.manifest, self.lock):
            path.write_text(path.read_text().replace(BASE, NEXT))
        self.assertEqual(subprocess.check_output(command, cwd=self.root, text=True).strip(), NEXT)

    def test_split_short_and_local_pins(self):
        original = self.manifest.read_text()
        for replacement in (NEXT, BASE[:7], "main"):
            self.manifest.write_text(original.replace(BASE, replacement, 1))
            with self.subTest(pin=replacement), self.assertRaisesRegex(ValueError, "Cargo.toml"):
                suite_pin.suite_pin(self.root)
        self.manifest.write_text(
            original.replace(f'git = "{SUITE}", rev = "{BASE}"', 'path = "../gpui"', 1)
        )
        with self.assertRaisesRegex(ValueError, "airwindows-gpui"):
            suite_pin.suite_pin(self.root)

    def test_stale_transitive_request_or_resolution(self):
        original = self.lock.read_text()
        for part in ("rev=", "#"):
            self.lock.write_text(original.replace(part + BASE, part + NEXT, 1))
            with self.subTest(part=part), self.assertRaisesRegex(ValueError, "airwindows-baseview"):
                suite_pin.suite_pin(self.root)

    def test_missing_direct_crate(self):
        self.lock.write_text(self.lock.read_text().rsplit("[[package]]", 1)[0])
        with self.assertRaisesRegex(ValueError, "airwindows-build"):
            suite_pin.suite_pin(self.root)
