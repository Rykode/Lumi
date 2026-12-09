"""Starts a release: bumps the version, dates the changelog, commits and tags. Nothing is pushed.

    python tools/release.py 1.0.1
    python tools/release.py 1.0.1 --no-tag   # bump and commit only; tag later with: git tag -a v1.0.1 -m "Lumi 1.0.1"

Afterwards `git push origin main v1.0.1` starts the release workflow, which builds Lumi-Setup.exe and
drafts the GitHub release with this version's changelog; publish the draft by hand.
"""
import datetime
import pathlib
import re
import subprocess
import sys

root = pathlib.Path(__file__).resolve().parent.parent


def git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=root, check=True, capture_output=True, text=True).stdout.strip()


def main(version: str, tag: bool = True) -> None:
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise SystemExit("the version looks like 1.2.3")
    if git("status", "--porcelain", "--untracked-files=no"):
        raise SystemExit("commit or stash your changes first")
    if tag and git("tag", "--list", f"v{version}"):
        raise SystemExit(f"v{version} already exists")

    changelog = root / "CHANGELOG.md"
    text = changelog.read_text(encoding="utf-8")
    unreleased = re.search(r"^## \[Unreleased\]\n(.*?)(?=^## \[|^\[)", text, re.M | re.S)
    if not unreleased or not unreleased.group(1).strip():
        raise SystemExit("write what changed under [Unreleased] in CHANGELOG.md first")
    previous = re.search(r"^## \[(\d+\.\d+\.\d+)\]", text, re.M)
    today = datetime.date.today().isoformat()
    text = text.replace("## [Unreleased]\n", f"## [Unreleased]\n\n## [{version}] - {today}\n", 1)
    text = re.sub(r"^\[Unreleased\]: .*$", f"[Unreleased]: https://github.com/Rykode/Lumi/compare/v{version}...HEAD", text, flags=re.M)
    if previous:
        link = f"[{version}]: https://github.com/Rykode/Lumi/compare/v{previous.group(1)}...v{version}"
        text = re.sub(r"^(\[Unreleased\]: .*)$", r"\1\n" + link, text, count=1, flags=re.M)
    changelog.write_text(text, encoding="utf-8")

    cargo = root / "Cargo.toml"
    cargo.write_text(re.sub(r'^version = ".*"$', f'version = "{version}"', cargo.read_text(encoding="utf-8"), count=1, flags=re.M), encoding="utf-8")
    subprocess.run(["cargo", "check", "--quiet"], cwd=root, check=True)

    git("add", "CHANGELOG.md", "Cargo.toml", "Cargo.lock")
    git("commit", "-m", f"Release {version}")
    if not tag:
        print(f"Committed {version} without a tag. To tag it: git tag -a v{version} -m \"Lumi {version}\"")
        return
    git("tag", "-a", f"v{version}", "-m", f"Lumi {version}")
    print(f"Committed and tagged v{version}. To start the release: git push origin main v{version}")


if __name__ == "__main__":
    arguments = [a for a in sys.argv[1:] if a != "--no-tag"]
    if len(arguments) != 1:
        raise SystemExit(__doc__)
    main(arguments[0].removeprefix("v"), tag="--no-tag" not in sys.argv)
