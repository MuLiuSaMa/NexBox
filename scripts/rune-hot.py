#!/usr/bin/env python3
"""NexBox Rune live dev loop — aligned with opencode's dev-fast workflow.

Usage:
    cargo rune-hot                       # cargo alias (wraps scripts/rune-hot-launcher -> this file)
    python scripts/rune-hot.py           # default --profile dev-fast
    python scripts/rune-hot.py --profile rune-dev
    python scripts/rune-hot.py --build-only
    pwsh scripts/dev-fast.ps1            # PowerShell wrapper with -Jobs / -Offline / -Profile

Design (aligned with opencode docs/fast-builds.md):
- Uses Cargo's built-in incremental compilation via the `dev-fast` profile (workspace O0,
  debug=0, codegen-units=64, incremental=true, lto=false; external deps cached at O2/cgu=32).
- Does NOT use RUSTC_WORKSPACE_WRAPPER or force CARGO_INCREMENTAL=0: wrapper binary changes
  polluted Cargo fingerprints and caused ping-pong full rebuilds. rust-lld is configured via
  `.cargo/config.toml` and CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER (linker-only env var,
  never RUSTFLAGS, so rustflags fingerprints stay clean).
- Watches `rune-ui/src` AND the extracted Lane C crate `rune-ui-base/src`.
- Closing the app window does NOT stop the watcher: the watcher keeps running and relaunches
  the window on the next saved edit, restoring the last route.
"""
from __future__ import annotations

import argparse
import os
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SRC_TAURI = ROOT / "desktop"
RUI = SRC_TAURI / "apps" / "desktop"
RBASE = SRC_TAURI / "crates" / "nexbox-rune-base"
HOT_DIR = SRC_TAURI / "target" / "rune-hot"


class Runner:
    def __init__(self, profile: str, build_only: bool, jobs: int | None, offline: bool):
        self.profile = profile
        self.build_only = build_only
        self.jobs = jobs
        self.offline = offline
        self.target_dir = SRC_TAURI / "target" / profile
        self.host_exe = self.target_dir / "NexBox.exe"
        self.proc: subprocess.Popen | None = None
        self._announced_exit = False

    def cargo_env(self) -> dict[str, str]:
        # Filter launcher metadata exported by outer `cargo run` (e.g. `cargo rune-hot`),
        # which otherwise invalidates nested build scripts and package fingerprints.
        env = {
            key: value
            for key, value in os.environ.items()
            if not key.startswith("CARGO_PKG_")
            and key not in {
                "CARGO_MANIFEST_DIR",
                "CARGO_MANIFEST_PATH",
                "CARGO_MANIFEST_LINKS",
                # Never inherit a stale workspace wrapper from a previous shell session.
                "RUSTC_WORKSPACE_WRAPPER",
                "NEXBOX_RUSTC_INCR_DIR",
                "NEXBOX_RUSTC_LLD",
            }
        }
        # Enable Cargo incremental compilation (profile also sets incremental=true).
        env["CARGO_INCREMENTAL"] = "1"
        # Use bundled rust-lld on Windows MSVC without touching RUSTFLAGS fingerprints.
        if os.name == "nt":
            env.setdefault("CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER", "rust-lld")
        if self.jobs:
            env["CARGO_BUILD_JOBS"] = str(self.jobs)
        return env

    def build(self) -> bool:
        cmd = [
            "cargo",
            "build",
            "-p",
            "nexbox-rune",
            "--bin",
            "NexBox",
            "--profile",
            self.profile,
            "--message-format",
            "short",
        ]
        if self.offline:
            cmd.append("--offline")

        print(f"\n[hot] $ {' '.join(cmd)}", flush=True)
        t0 = time.time()
        # Low priority on Windows so compiling never freezes mouse/desktop.
        flags = subprocess.BELOW_NORMAL_PRIORITY_CLASS if os.name == "nt" else 0
        env = self.cargo_env()
        try:
            res = subprocess.run(cmd, cwd=str(SRC_TAURI), env=env, creationflags=flags)
        except KeyboardInterrupt:
            print("[hot] build interrupted by user.", flush=True)
            return False
        dt = time.time() - t0
        if res.returncode == 0:
            print(f"[hot] build OK in {dt:.1f}s (profile={self.profile})", flush=True)
            return True
        print(f"[hot] build FAILED after {dt:.1f}s (exit {res.returncode})", flush=True)
        return False

    def stop_host(self) -> None:
        if self.proc is None:
            return
        pid = self.proc.pid
        if self.proc.poll() is None:
            subprocess.run(["taskkill", "/PID", str(pid), "/T", "/F"], capture_output=True)
        try:
            self.proc.wait(timeout=5)
        except Exception:
            pass
        self.proc = None

    def read_route(self) -> str | None:
        p = HOT_DIR / "current_route.txt"
        if p.exists():
            try:
                return p.read_text(encoding="utf-8").strip() or None
            except OSError:
                return None
        return None

    def start_host(self, route: str | None = None) -> None:
        if os.name == "nt":
            for image in ("NexBox.exe", "nexbox-rune.exe"):
                subprocess.run(["taskkill", "/IM", image, "/T", "/F"], capture_output=True)
        env = dict(os.environ)
        env["NEXBOX_HOT_DIR"] = str(HOT_DIR)
        env["NEXBOX_RUNE_NO_UAC"] = "1"
        if route:
            env["NEXBOX_INITIAL_ROUTE"] = route
        self.proc = subprocess.Popen([str(self.host_exe)], cwd=str(SRC_TAURI), env=env)
        self._announced_exit = False
        print(
            f"[hot] launched NexBox.exe pid={self.proc.pid} route={route or '(default)'}",
            flush=True,
        )

    def rebuild_and_relaunch(self, first: bool) -> bool:
        t_all = time.time()
        prev_exe = self.target_dir / "NexBox-prev.exe"
        moved = False
        if not first and self.host_exe.exists():
            prev_exe.unlink(missing_ok=True)
            try:
                os.replace(self.host_exe, prev_exe)
                moved = True
            except OSError as e:
                print(f"[hot] could not move running exe aside: {e}", flush=True)

        ok = self.build()
        if not ok:
            if moved and prev_exe.exists() and not self.host_exe.exists():
                try:
                    os.replace(prev_exe, self.host_exe)
                except OSError:
                    pass
            return False

        # Route captured from the last live window before killing it.
        route = None if first else self.read_route()
        self.stop_host()
        self.start_host(route)
        print(f"[hot] total rebuild + relaunch cycle: {time.time() - t_all:.1f}s", flush=True)
        return True

    def watch_dirs(self) -> list[Path]:
        return [d for d in (RUI / "src", RBASE / "src") if d.is_dir()]

    def extra_manifests(self) -> list[Path]:
        return [
            RUI / "Cargo.toml",
            RUI / "build.rs",
            RBASE / "Cargo.toml",
            SRC_TAURI / "Cargo.toml",
        ]

    def snapshot_sources(self) -> dict[Path, int]:
        snap: dict[Path, int] = {}
        for base in self.watch_dirs():
            for p in base.rglob("*.rs"):
                try:
                    snap[p] = p.stat().st_mtime_ns
                except OSError:
                    pass
        for p in self.extra_manifests():
            try:
                snap[p] = p.stat().st_mtime_ns
            except OSError:
                pass
        return snap

    def watch(self) -> None:
        snap = self.snapshot_sources()
        pending: list[Path] = []
        last_change = 0.0
        dirs_txt = ", ".join(str(d.relative_to(ROOT)) for d in self.watch_dirs())
        print(f"\n[hot] Watching {dirs_txt} ... Ctrl+C to stop.", flush=True)
        print("[hot] Note: closing the window keeps watching; save any .rs file to relaunch.", flush=True)
        while True:
            time.sleep(0.35)
            cur = self.snapshot_sources()
            changed = [p for p, mt in cur.items() if snap.get(p) != mt] + [
                p for p in snap if p not in cur
            ]
            if changed:
                for c in changed:
                    if c not in pending:
                        pending.append(c)
                last_change = time.time()
            snap = cur

            # FIXED: previously closing the window exited the watcher (`break`), silently
            # disabling all subsequent hot edits until `cargo rune-hot` was rerun manually.
            # Now we keep watching and relaunch on the next edit.
            if self.proc is not None and self.proc.poll() is not None:
                if not self._announced_exit:
                    print(
                        f"[hot] NexBox.exe exited (code {self.proc.returncode}); "
                        "watcher still active.",
                        flush=True,
                    )
                    self._announced_exit = True
                self.proc = None

            if pending and time.time() - last_change >= 0.45:
                batch = list(pending)
                pending.clear()
                for p in batch[:8]:
                    try:
                        rel = p.relative_to(ROOT).as_posix()
                    except ValueError:
                        rel = str(p)
                    print(f"[hot] changed: {rel}", flush=True)
                if len(batch) > 8:
                    print(f"[hot] ... and {len(batch) - 8} more files", flush=True)
                self.rebuild_and_relaunch(first=False)


def main() -> int:
    ap = argparse.ArgumentParser(description="NexBox Rune dev-fast live loop")
    ap.add_argument("--profile", default="dev-fast", help="Cargo profile (default: dev-fast)")
    ap.add_argument("--jobs", type=int, default=None, help="Cargo build jobs (limits peak RAM)")
    ap.add_argument("--offline", action="store_true", help="Pass --offline to cargo build")
    ap.add_argument("--build-only", action="store_true", help="Compile only and exit, do not open window")
    args = ap.parse_args()

    HOT_DIR.mkdir(parents=True, exist_ok=True)
    for stale in ("current.txt", "need_restart"):
        (HOT_DIR / stale).unlink(missing_ok=True)

    r = Runner(args.profile, args.build_only, args.jobs, args.offline)
    try:
        if args.build_only:
            return 0 if r.build() else 1
        if not r.rebuild_and_relaunch(first=True):
            return 1
        r.watch()
    except KeyboardInterrupt:
        print("\n[hot] Ctrl+C received, stopping...", flush=True)
    finally:
        r.stop_host()
    return 0


if __name__ == "__main__":
    sys.exit(main())
