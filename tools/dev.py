"""Rebuild and relaunch Lumi whenever the source changes, so you never compile by hand.

    python tools/dev.py             # notch
    python tools/dev.py --pill      # anything after the script name goes to Lumi

The new build is started before the old one is stopped, and each run is a fresh copy of the
exe, so the build never fights the running app for the file. A failed build leaves the running
Lumi alone and prints the compiler's errors. Settings are kept in %APPDATA%\\Lumi, so they
carry over; what is not saved (pinned, open page) resets. Stop with Ctrl+C.
"""

import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = ROOT / "target" / "hot"
RUNS = TARGET / "run"
WATCHED = [ROOT / "src", ROOT / "Cargo.toml", ROOT / "Cargo.lock", ROOT / "build.rs"]
QUIET_FOR = 0.4


def stamp():
    """The newest modification time among the watched files."""
    newest = 0.0
    for item in WATCHED:
        if item.is_file():
            newest = max(newest, item.stat().st_mtime)
        elif item.is_dir():
            for path in item.rglob("*"):
                if path.suffix in (".rs", ".toml") and path.is_file():
                    newest = max(newest, path.stat().st_mtime)
    return newest


def build():
    started = time.time()
    result = subprocess.run(
        ["cargo", "build", "--target-dir", str(TARGET), "--color", "always"], cwd=ROOT
    )
    return result.returncode == 0, time.time() - started


def stop(process):
    if process and process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=3)
        except subprocess.TimeoutExpired:
            process.kill()


def launch(count, args):
    # Each run has a folder of its own, so the program is always called lumi.exe in Task Manager and the tray.
    folder = RUNS / str(count)
    folder.mkdir(parents=True, exist_ok=True)
    exe = folder / "lumi.exe"
    shutil.copy2(TARGET / "debug" / "lumi.exe", exe)
    # Old copies are no longer needed (the one still running is locked, and is skipped).
    for old in RUNS.iterdir():
        if old != folder:
            shutil.rmtree(old, ignore_errors=True)
            try:
                old.unlink()
            except OSError:
                pass
    return subprocess.Popen([str(exe), *args], cwd=ROOT)


def main():
    args = sys.argv[1:]
    process, count, seen = None, 0, 0.0
    print("Watching src/ for changes. Ctrl+C to stop.")
    try:
        while True:
            now = stamp()
            if now > seen:
                # Wait until saves have stopped, so a burst of edits builds once.
                while True:
                    time.sleep(QUIET_FOR)
                    later = stamp()
                    if later == now:
                        break
                    now = later
                seen = now
                ok, took = build()
                if ok:
                    count += 1
                    fresh = launch(count, args)
                    stop(process)
                    process = fresh
                    print(f"\n[dev] built in {took:.1f}s and restarted (run {count})")
                else:
                    print("\n[dev] build failed; the running Lumi is unchanged")
            elif process is not None and process.poll() is not None:
                # Lumi was quit (for example from its settings window): wait for the next change.
                print("[dev] Lumi exited; save a file to start it again")
                process = None
            time.sleep(0.3)
    except KeyboardInterrupt:
        pass
    finally:
        stop(process)


if __name__ == "__main__":
    main()
