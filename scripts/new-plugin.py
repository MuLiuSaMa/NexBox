#!/usr/bin/env python3
"""Scaffold a Lane A JS plugin (modeled on opencode's scripts/new-plugin.ps1).

Usage:
    python scripts/new-plugin.py <kebab-id> [显示标题]

Creates `plugins/<id>/plugin.toml` and `plugins/<id>/init.js` with saveHotState/loadHotState.
If `plugin-studio` is running, it auto-detects the new folder within ~0.5s with 0 ms Rust compile.
"""
from __future__ import annotations

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]

TEMPLATE_JS = '''const ui = require("@rune/ui");

// 直接修改本文件并保存：界面毫秒级刷新，下方 count 状态自动保留（0ms Rust 编译）。
const state = { count: 0 };

module.exports = {
  render(view) {
    return ui.col({ key: "root", w: "full", h: "full", pad: 20, gap: 12, fill: "bg" }, [
      ui.text("__TITLE__", { size: 20, weight: "semibold" }),
      ui.col({ pad: 16, gap: 10, radius: 12, fill: "card", border: "card-border", borderWidth: 1 }, [
        ui.text("计数: " + state.count, { size: 32, color: ui.hex("#0EA5E9") }),
        ui.row({ gap: 8 }, [
          ui.row({ key: "inc", px: 14, py: 6, radius: 8, fill: "control-off", onPress() { state.count += 1; } }, [
            ui.text("+1", { size: 13 }),
          ]),
          ui.row({ key: "reset", px: 14, py: 6, radius: 8, fill: "control-off", onPress() { state.count = 0; } }, [
            ui.text("重置", { size: 13 }),
          ]),
        ]),
      ]),
    ]);
  },
  saveHotState() {
    return state;
  },
  loadHotState(saved) {
    if (saved && typeof saved.count === "number") {
      state.count = saved.count;
    }
  },
};
'''


def main() -> int:
    if len(sys.argv) < 2:
        print("Usage: python scripts/new-plugin.py <kebab-id> [Title]", file=sys.stderr)
        return 2
    pid = sys.argv[1].strip()
    if not re.fullmatch(r"[a-z][a-z0-9-]*", pid):
        print("plugin id must match ^[a-z][a-z0-9-]*$ (lowercase kebab-case)", file=sys.stderr)
        return 2
    title = sys.argv[2].strip() if len(sys.argv) > 2 else pid

    d = ROOT / "plugins" / pid
    if d.exists():
        print(f"error: plugin directory already exists: {d}", file=sys.stderr)
        return 1
    d.mkdir(parents=True)

    (d / "plugin.toml").write_text(
        f'id = "{pid}"\nname = "{title}"\nversion = "0.1.0"\nentry = "init.js"\n',
        encoding="utf-8",
    )
    (d / "init.js").write_text(TEMPLATE_JS.replace("__TITLE__", title), encoding="utf-8")
    print(f"Created Lane A plugin: plugins/{pid}/")
    print("Next step (0 ms Rust rebuild; hot reloads on save):")
    print("  pwsh scripts/plugin-studio.ps1")
    return 0


if __name__ == "__main__":
    sys.exit(main())
