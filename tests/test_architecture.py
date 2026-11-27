"""Luna architecture brake (stdlib only). Rules and owners live in ARCH.md.

Run from the repo root: python3 -m unittest tests/test_architecture.py -v
"""

import re
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LUNA = Path("luna")
SRC = LUNA / "src"
CORE = "core"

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

# Size brake: a .rs or .slint file under luna/ over this many lines fails, unless its first line is
# `// arch: size-exception <reason>` (the reason is required).
MAX_LINES = 400
SIZE_EXCEPTION_RE = re.compile(r"^//+\s*arch: size-exception\s+\S")

# Owners (paths relative to luna/src). They mirror the "Single owner per effect" table in ARCH.md.
SLINT_OWNERS = {
    "ui_bridge/mod.rs",
    "ui_bridge/home.rs",
    "ui_bridge/settings.rs",
    "ui_bridge/power.rs",
    "ui_bridge/network.rs",
    "ui_bridge/netconf.rs",
    "ui_bridge/bluetooth.rs",
    "ui_bridge/audio.rs",
    "ui_bridge/display.rs",
    "ui_bridge/system.rs",
    "ui_bridge/toast.rs",
}
# `timed.rs` is the runner the audio and display owners use (no effect of its own).
COMMAND_OWNERS = {
    "adapters/moonlight.rs",
    "adapters/timed.rs",
    "adapters/vault/owner.rs",
    "adapters/diag.rs",
}
DBUS_OWNERS = {
    "adapters/network/nm.rs",
    "adapters/network/proxies.rs",
    "adapters/network/fake.rs",
    "adapters/network/dbus_tests.rs",
    "adapters/network/fake/ip.rs",
    "adapters/bluetooth/bluez.rs",
    "adapters/bluetooth/agent.rs",
    "adapters/bluetooth/proxies.rs",
    "adapters/bluetooth/fake.rs",
    "adapters/bluetooth/fake/device.rs",
    "adapters/bluetooth/dbus_tests.rs",
    "adapters/power.rs",
}

# Shared files of core/: any domain file may import them. The rest of core/ are domains, and a domain
# imports no other domain (only these shared files and the coordinator `nav`).
CORE_SHARED = {"mod.rs", "nav.rs", "types.rs"}
CORE_REF_RE = re.compile(r"\b(?:super|crate::core)::(\w+)")

SLINT_RE = re.compile(r"\bslint\s*::|\buse\s+slint\b|\bextern\s+crate\s+slint\b|\bslint\s*!|\binclude_modules\s*!")
COMMAND_RE = re.compile(r"\bCommand\s*::\s*new\b")
ZBUS_RE = re.compile(r"\bzbus\b")


def rs_files(root: Path):
    src = root / SRC
    if not src.is_dir():
        return []
    return sorted(src.rglob("*.rs"))


def sized_files(root: Path):
    """Every .rs and .slint under luna/, build output excluded."""
    base = root / LUNA
    if not base.is_dir():
        return []
    return sorted(
        f for f in list(base.rglob("*.rs")) + list(base.rglob("*.slint")) if "target" not in f.relative_to(base).parts
    )


def core_domains(root: Path) -> set:
    """Stems of the domain files in core/ (every .rs there that is not a shared file)."""
    core = root / SRC / CORE
    if not core.is_dir():
        return set()
    return {f.stem for f in core.glob("*.rs") if f.name not in CORE_SHARED}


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
            problems.append(f"luna/src/{rel} imports slint (only ui_bridge may)")
        if rel not in COMMAND_OWNERS and COMMAND_RE.search(src):
            problems.append(f"luna/src/{rel} uses Command::new outside the owners")
        if rel not in DBUS_OWNERS and ZBUS_RE.search(src):
            problems.append(f"luna/src/{rel} uses zbus outside the D-Bus owners")

        if rel.startswith(CORE + "/") and f.name not in CORE_SHARED:
            domains = core_domains(root) - {f.stem}
            for ref in sorted(set(CORE_REF_RE.findall(src)) & domains):
                problems.append(f"luna/src/{rel} imports the core domain '{ref}' (only nav and shared types)")

    for f in sized_files(root):
        text_f = f.read_text(encoding="utf-8")
        lines = text_f.splitlines()
        if len(lines) > MAX_LINES:
            first = lines[0] if lines else ""
            if not SIZE_EXCEPTION_RE.match(first):
                rel = f.relative_to(root).as_posix()
                problems.append(f"{rel} has {len(lines)} lines (max {MAX_LINES}; or size-exception on line 1)")
    return problems


class ArchitectureTest(unittest.TestCase):
    def test_repo_passes(self):
        self.assertEqual(check_repo(ROOT), [])

    def _repo(self, tmp: Path, arch_text=None, files=None):
        """Builds a minimal repo; by default it copies the real ARCH.md.

        Keys are relative to luna/src, except keys starting with 'ui/', which are relative to luna/."""
        if arch_text is None:
            arch_text = (ROOT / "ARCH.md").read_text(encoding="utf-8")
        if arch_text is not False:
            (tmp / "ARCH.md").write_text(arch_text, encoding="utf-8")
        for rel, body in (files or {}).items():
            base = tmp / LUNA if rel.startswith("ui/") else tmp / SRC
            path = base / rel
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
            repo = self._repo(Path(d), files={"adapters/audio.rs": "use slint::ComponentHandle;\n"})
            problems = check_repo(repo)
            self.assertTrue(any("imports slint" in p for p in problems))

    def test_slint_in_ui_bridge_passes(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"ui_bridge/mod.rs": "use slint::ComponentHandle;\n"})
            self.assertEqual(check_repo(repo), [])

    def test_command_outside_allowlist_fails(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"core/state.rs": "let _ = std::process::Command::new(\"x\");\n"})
            problems = check_repo(repo)
            self.assertTrue(any("Command::new" in p for p in problems))

    def test_command_in_owner_passes(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"adapters/moonlight.rs": "Command::new(\"moonlight\");\n"})
            self.assertEqual(check_repo(repo), [])

    def test_zbus_outside_owner_fails(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"adapters/vault.rs": "use zbus::Connection;\n"})
            problems = check_repo(repo)
            self.assertTrue(any("zbus" in p for p in problems))

    def test_uncited_module_fails(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"adapters/zz_naocitado.rs": "\n"})
            problems = check_repo(repo)
            self.assertTrue(any("zz_naocitado.rs" in p and "is not cited" in p for p in problems))

    def test_empty_luna_passes(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(check_repo(self._repo(Path(d))), [])

    def test_oversized_rust_fails(self):
        with tempfile.TemporaryDirectory() as d:
            body = "\n" * (MAX_LINES + 1)
            problems = check_repo(self._repo(Path(d), files={"adapters/moonlight.rs": body}))
            self.assertTrue(any("has 401 lines" in p for p in problems))

    def test_oversized_slint_fails(self):
        with tempfile.TemporaryDirectory() as d:
            body = "\n" * (MAX_LINES + 1)
            problems = check_repo(self._repo(Path(d), files={"ui/screens/home.slint": body}))
            self.assertTrue(any("home.slint has 401 lines" in p for p in problems))

    def test_size_exception_with_reason_passes(self):
        with tempfile.TemporaryDirectory() as d:
            body = "// arch: size-exception generated table of keys\n" + "\n" * MAX_LINES
            self.assertEqual(check_repo(self._repo(Path(d), files={"adapters/moonlight.rs": body})), [])

    def test_size_exception_without_reason_fails(self):
        with tempfile.TemporaryDirectory() as d:
            body = "// arch: size-exception\n" + "\n" * MAX_LINES
            problems = check_repo(self._repo(Path(d), files={"adapters/moonlight.rs": body}))
            self.assertTrue(any("has 401 lines" in p for p in problems))

    def test_core_domain_importing_another_domain_fails(self):
        with tempfile.TemporaryDirectory() as d:
            files = {
                "core/hosts.rs": "use super::settings::Thing;\n",
                "core/settings.rs": "\n",
            }
            problems = check_repo(self._repo(Path(d), files=files))
            self.assertTrue(any("core/hosts.rs imports the core domain 'settings'" in p for p in problems))

    def test_core_domain_importing_nav_and_types_passes(self):
        with tempfile.TemporaryDirectory() as d:
            files = {
                "core/hosts.rs": "use super::nav::Focus;\nuse super::types::Request;\n",
                "core/nav.rs": "use super::hosts::AppsState;\n",
            }
            self.assertEqual(check_repo(self._repo(Path(d), files=files)), [])


if __name__ == "__main__":
    unittest.main()
