"""Freio de arquitetura do Luna (só stdlib). Regras e donos estão no ARCH.md.

Rodar da raiz do repo: python3 -m unittest tests/test_architecture.py -v
"""

import re
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = Path("luna") / "src"

# Seções mínimas do ARCH.md, nesta ordem (harness/arch-format.md).
SECTIONS = [
    "## Camadas",
    "## Direção de dependência",
    "## Dono único por efeito",
    "## Eventos",
    "## Estado vivo no tmux",
    "## UI",
    "## Ciclo de vida de sessão",
    "## Adaptadores de agente",
    "## Config e estado",
    "## Idioma e contratos",
    "## Dívidas conhecidas",
    "## Manutenção",
]

# Donos (caminhos relativos a luna/src). Espelham a tabela "Dono único por efeito" do ARCH.md.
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
    """Devolve a lista de violações; vazia significa que o freio passa."""
    arch = root / "ARCH.md"
    if not arch.is_file():
        return ["ARCH.md ausente na raiz"]
    text = arch.read_text(encoding="utf-8")
    headings = [line.rstrip() for line in text.splitlines() if line.startswith("## ")]

    problems = []
    for section in SECTIONS:
        if section not in headings:
            problems.append(f"ARCH.md sem a seção '{section}'")
    present = [headings.index(s) for s in SECTIONS if s in headings]
    if present != sorted(present):
        problems.append("seções mínimas do ARCH.md fora de ordem")

    for owner in sorted(COMMAND_OWNERS | DBUS_OWNERS | SLINT_OWNERS):
        if owner not in text:
            problems.append(f"dono '{owner}' da allowlist não citado no ARCH.md")

    for f in rs_files(root):
        rel = f.relative_to(root / SRC).as_posix()
        cited = rel in text
        if not cited and f.name == "mod.rs" and rel != "mod.rs":
            cited = rel[: -len("mod.rs")] in text  # core/mod.rs é citado como core/
        if not cited:
            problems.append(f"módulo luna/src/{rel} não citado no ARCH.md")

        src = f.read_text(encoding="utf-8")
        if rel not in SLINT_OWNERS and SLINT_RE.search(src):
            problems.append(f"luna/src/{rel} importa slint (só ui_bridge.rs pode)")
        if rel not in COMMAND_OWNERS and COMMAND_RE.search(src):
            problems.append(f"luna/src/{rel} usa Command::new fora dos donos")
        if rel not in DBUS_OWNERS and ZBUS_RE.search(src):
            problems.append(f"luna/src/{rel} usa zbus fora dos donos de D-Bus")
    return problems


class ArchitectureTest(unittest.TestCase):
    def test_repo_passa(self):
        self.assertEqual(check_repo(ROOT), [])

    def _repo(self, tmp: Path, arch_text=None, files=None):
        """Monta um repo mínimo; por padrão copia o ARCH.md real."""
        if arch_text is None:
            arch_text = (ROOT / "ARCH.md").read_text(encoding="utf-8")
        if arch_text is not False:
            (tmp / "ARCH.md").write_text(arch_text, encoding="utf-8")
        for rel, body in (files or {}).items():
            path = tmp / SRC / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(body, encoding="utf-8")
        return tmp

    def test_sem_arch_reprova(self):
        with tempfile.TemporaryDirectory() as d:
            problems = check_repo(self._repo(Path(d), arch_text=False))
            self.assertTrue(any("ARCH.md ausente" in p for p in problems))

    def test_secao_faltando_reprova(self):
        real = (ROOT / "ARCH.md").read_text(encoding="utf-8")
        broken = real.replace("## Eventos\n", "## Evento\n", 1)
        with tempfile.TemporaryDirectory() as d:
            problems = check_repo(self._repo(Path(d), arch_text=broken))
            self.assertTrue(any("'## Eventos'" in p for p in problems))

    def test_slint_fora_de_ui_bridge_reprova(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"effects/audio.rs": "use slint::ComponentHandle;\n"})
            problems = check_repo(repo)
            self.assertTrue(any("importa slint" in p for p in problems))

    def test_slint_em_ui_bridge_passa(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"ui_bridge.rs": "use slint::ComponentHandle;\n"})
            self.assertEqual(check_repo(repo), [])

    def test_command_fora_da_allowlist_reprova(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"core/state.rs": "let _ = std::process::Command::new(\"x\");\n"})
            problems = check_repo(repo)
            self.assertTrue(any("Command::new" in p for p in problems))

    def test_command_no_dono_passa(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"effects/moonlight.rs": "Command::new(\"moonlight\");\n"})
            self.assertEqual(check_repo(repo), [])

    def test_zbus_fora_do_dono_reprova(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"effects/vault.rs": "use zbus::Connection;\n"})
            problems = check_repo(repo)
            self.assertTrue(any("zbus" in p for p in problems))

    def test_modulo_nao_citado_reprova(self):
        with tempfile.TemporaryDirectory() as d:
            repo = self._repo(Path(d), files={"effects/zz_naocitado.rs": "\n"})
            problems = check_repo(repo)
            self.assertTrue(any("zz_naocitado.rs" in p and "não citado" in p for p in problems))

    def test_luna_vazio_passa(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(check_repo(self._repo(Path(d))), [])


if __name__ == "__main__":
    unittest.main()
