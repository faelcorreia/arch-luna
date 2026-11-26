"""Luna architecture brake (stdlib only). Rules and owners live in ARCH.md.

Run from the repo root: python3 -m unittest tests/test_architecture.py -v
"""

import re
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = Path("luna") / "src"

# Minimum ARCH.md sections, in this order (harness/arch-format.md).
SECTIONS = [
    "## Layers",
    "## Dependency direction",
    "## Single owner per effect",
    "## Events",
    "## Live state in tmux",
    "## UI",
    "## Session lifecycle",
    "## Agent adapters",
    "## Config and state",
    "## Language and contracts",
    "## Known debts",
    "## Maintenance",
]

# Owners (paths relative to luna/src). They mirror the "Single owner per effect" table in ARCH.md.
SLINT_OWNERS = {"ui_bridge.rs"}
COMMAND_OWNERS = {
    "effects/moonlight.rs",
    "effects/audio.rs",
    "effects/display.rs",
    "effects/vault.rs",
    "effects/diag.rs",
}
DBUS_OWNERS = {"effects/network.rs", "effects/bluetooth.rs", "effects/power.rs"}

SLINT_RE = re.compile(r"\bslint\s*::|\buse\s+slint\b|\bextern\s+crate\s+slint\b|\bslint\s*!|\binclude_modules\s*!")
COMMAND_RE = re.compile(r"\bCommand\s*::\s*new\b")
ZBUS_RE = re.compile(r"\bzbus\b")


def rs_files(root: Path):
    src = root / SRC
    if not src.is_dir():
        return []
    return sorted(src.rglob("*.rs"))


def check_repo(root: Path) -> list:
    """Returns the list of violations; empty means the brake passes."""
    arch = root / "ARCH.md"
    if not arch.is_file():
        return ["ARCH.md missing at the root"]
    text = arch.read_text(encoding="utf-8")
    headings = [line.rstrip() for line in text.splitlines() if line.startswith("## ")]

    problems = []
    for section in SECTIONS:
        if section not in headings:
            problems.append(f"ARCH.md has no section '{section}'")
    present = [headings.index(s) for s in SECTIONS if s in headings]
    if present != sorted(present):
        problems.append("minimum ARCH.md sections out of order")

    for owner in sorted(COMMAND_OWNERS | DBUS_OWNERS | SLINT_OWNERS):
        if owner not in text:
            problems.append(f"owner '{owner}' from the allowlist is not cited in ARCH.md")

    for f in rs_files(root):
        rel = f.relative_to(root / SRC).as_posix()
        cited = rel in text
        if not cited and f.name == "mod.rs" and rel != "mod.rs":
            cited = rel[: -len("mod.rs")] in text  # core/mod.rs is cited as core/
        if not cited:
            problems.append(f"module luna/src/{rel} is not cited in ARCH.md")

        src = f.read_text(encoding="utf-8")
        if rel not in SLINT_OWNERS and SLINT_RE.search(src):
            problems.append(f"luna/src/{rel} imports slint (only ui_bridge.rs may)")
        if rel not in COMMAND_OWNERS and COMMAND_RE.search(src):
            problems.append(f"luna/src/{rel} uses Command::new outside the owners")
        if rel not in DBUS_OWNERS and ZBUS_RE.search(src):
            problems.append(f"luna/src/{rel} uses zbus outside the D-Bus owners")
    return problems


class ArchitectureTest(unittest.TestCase):
    def test_repo_passes(self):
        self.assertEqual(check_repo(ROOT), [])

    def _repo(self, tmp: Path, arch_text=None, files=None):
        """Builds a minimal repo; by default it copies the real ARCH.md."""
        if arch_text is None:
            arch_text = (ROOT / "ARCH.md").read_text(encoding="utf-8")
        if arch_text is not False:
            (tmp / "ARCH.md").write_text(arch_text, encoding="utf-8")
        for rel, body in (files or {}).items():
            path = tmp / SRC / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(body, encoding="utf-8")
        return tmp

    def test_missing_arch_fails(self):
        with tempfile.TemporaryDirectory() as d:
            problems = check_repo(self._repo(Path(d), arch_text=False))
            self.assertTrue(any("ARCH.md missing" in p for p in problems))

    def test_missing_section_fails(self):
        real = (ROOT / "ARCH.md").read_text(encoding="utf-8")
        broken = real.replace("## Events\n", "## Event\n", 1)
        with tempfile.TemporaryDirectory() as d:
            problems = check_repo(self._repo(Path(d), arch_text=broken))
            self.assertTrue(any("'## Events'" in p for p in problems))

    def test_slint_outside_ui_bridge_fails(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"effects/audio.rs": "use slint::ComponentHandle;\n"})
            problems = check_repo(repo)
            self.assertTrue(any("imports slint" in p for p in problems))

    def test_slint_in_ui_bridge_passes(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"ui_bridge.rs": "use slint::ComponentHandle;\n"})
            self.assertEqual(check_repo(repo), [])

    def test_command_outside_allowlist_fails(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"core/state.rs": "let _ = std::process::Command::new(\"x\");\n"})
            problems = check_repo(repo)
            self.assertTrue(any("Command::new" in p for p in problems))

    def test_command_in_owner_passes(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"effects/moonlight.rs": "Command::new(\"moonlight\");\n"})
            self.assertEqual(check_repo(repo), [])

    def test_zbus_outside_owner_fails(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"effects/vault.rs": "use zbus::Connection;\n"})
            problems = check_repo(repo)
            self.assertTrue(any("zbus" in p for p in problems))

    def test_uncited_module_fails(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"effects/zz_naocitado.rs": "\n"})
            problems = check_repo(repo)
            self.assertTrue(any("zz_naocitado.rs" in p and "is not cited" in p for p in problems))

    def test_empty_luna_passes(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(check_repo(self._repo(Path(d))), [])


if __name__ == "__main__":
    unittest.main()
