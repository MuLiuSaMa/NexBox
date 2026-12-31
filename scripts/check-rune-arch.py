#!/usr/bin/env python3
"""NexBox Rune architecture guardrails (modeled on opencode's Three-Lane rule).

Lane C (`src-tauri/rune-ui-base`) is the stable shared foundation (theme, glass, icons, fonts,
i18n, api). It must NEVER import upper-layer UI modules (`state`, `pages`, `ui`, `comp`,
`widgets`, `views`, `shell`, `app`, `windows`), otherwise stable base code gets pulled into
every page edit's recompilation.

This script is pure static analysis (stdlib only, no cargo/rustc invocation, <0.2s).
Exit code 0 = architecture clean; non-zero = violations found.
"""
from __future__ import annotations

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
BASE_SRC = ROOT / "desktop" / "crates" / "nexbox-rune-base" / "src"
UI_SRC = ROOT / "desktop" / "apps" / "desktop" / "src"

UPPER_LAYERS = {"app", "bootstrap", "comp", "pages", "shell", "state", "ui", "views", "widgets", "windows"}


def strip_comments_and_strings(text: str) -> str:
    # Remove line comments and string literals so doc examples mentioning `crate::pages` don't trigger false alarms.
    text = re.sub(r'"(?:\\.|[^"\\])*"', '""', text)
    text = re.sub(r"//[^\n]*", "", text)
    return text


def main() -> int:
    violations: list[str] = []

    if not BASE_SRC.is_dir():
        print(f"[arch] MISSING base crate dir: {BASE_SRC}")
        return 1

    base_roots = {p.stem for p in BASE_SRC.glob("*.rs") if p.name != "lib.rs"}

    # 1. Lane C base must not reference upper layers (crate::upper or self-references outside base_roots).
    for p in BASE_SRC.rglob("*.rs"):
        clean = strip_comments_and_strings(p.read_text(encoding="utf-8", errors="ignore"))
        for m in re.finditer(r"\bcrate::([a-zA-Z_][a-zA-Z0-9_]*)", clean):
            target = m.group(1)
            if target in UPPER_LAYERS:
                violations.append(f"{p.relative_to(ROOT)}: Lane C base references upper layer crate::{target}")
            elif target not in base_roots and target != "super":
                violations.append(f"{p.relative_to(ROOT)}: unresolved base crate::{target}")

    # 2. UI crate root must not reference base modules via non-existent module declarations
    #    (they are re-exported via `pub use nexbox_rune_base::{...}`).
    lib_txt = (UI_SRC / "lib.rs").read_text(encoding="utf-8")
    for mod_name in base_roots:
        if re.search(rf"^\s*pub\s+mod\s+{mod_name}\s*;", lib_txt, re.M):
            violations.append(f"rune-ui/src/lib.rs redeclares `{mod_name}` which now belongs to nexbox-rune-base")

    if violations:
        print(f"[arch] FAILED ({len(violations)} violations):")
        for v in violations[:50]:
            print("  -", v)
        return 1

    base_lines = sum(len(p.read_text(encoding="utf-8", errors="ignore").splitlines()) for p in BASE_SRC.rglob("*.rs"))
    ui_lines = sum(len(p.read_text(encoding="utf-8", errors="ignore").splitlines()) for p in UI_SRC.rglob("*.rs"))
    print(f"[arch] OK: Lane C base isolated ({base_lines} lines cached separately); remaining UI crate = {ui_lines} lines.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
