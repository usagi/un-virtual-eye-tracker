"""Offline release job. Start only from an externally verified, disposable checkout."""
import argparse
import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[3]
APP = ROOT / "apps/native"


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def check_checkout(revision, root=ROOT):
    require(re.fullmatch("[0-9a-f]{40}", revision), "Expected approved full revision")
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=root).strip()
    require(git("rev-parse", "HEAD") == revision.encode(), "Unapproved revision")
    require(not git("status", "--porcelain", "--ignored", "--untracked-files=normal"),
            "Use a clean disposable checkout, including ignored files")
    require(not git("ls-files", "apps/native/.private", "apps/native/vendor/unuit"),
            "Private sources or obsolete native snapshots in checkout")


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--revision", required=True)
    cli.add_argument("--bundle", required=True, type=Path)
    cli.add_argument("--extrude", required=True, type=Path)
    args = cli.parse_args()
    require(not os.environ.get("GITHUB_ACTIONS"), "Run outside GitHub Actions")
    check_checkout(args.revision)
    require(os.environ.get("CARGO_HOME"), "Dedicated prefilled offline Cargo home required")
    args.bundle, args.extrude = args.bundle.resolve(), args.extrude.resolve()
    os.chdir(ROOT)
    os.environ.update(CARGO_NET_OFFLINE="true", CARGO_TARGET_DIR=str(ROOT/"target/review/unpm"))
    out = ROOT / "target/native-package"
    def run(*cmd):
        subprocess.run(cmd, check=True)
    def python(name, *params):
        run(sys.executable, "-B", "-X", "utf8", APP / name, *params)
    python("prepare_theme.py")
    python("release_check.py")
    python("test_release_check.py")
    run("cargo", "test", "--release", "--frozen", "--manifest-path", APP / "Cargo.toml",
        "--bin", "unvet", "--", "--test-threads=1")
    python("managed.py", "--bundle", args.bundle, "--extrude", args.extrude, "--output-dir", out)
    asset, = out.glob("*.zip")
    digest = subprocess.check_output([sys.executable, "-B", "-X", "utf8", APP / "release_check.py",
                                      "--package", asset], text=True)
    (out / "SHA256SUMS").write_text(digest, encoding="ascii")
    print(digest.strip())


if __name__ == "__main__":
    main()
