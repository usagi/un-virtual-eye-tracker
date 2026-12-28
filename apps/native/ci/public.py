"Run the native tests against the exact MIT theme shipped with the product."
import os
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent.parent


def run():
    subprocess.run([sys.executable, "-B", "prepare_theme.py"], cwd=HERE, check=True)
    env = dict(os.environ)
    env.setdefault("CARGO_TARGET_DIR", str(HERE.parents[1] / "target/review/unpm"))
    subprocess.run(["cargo", "test", "--release", "--locked", "--bin", "unvet",
                    "--", "--test-threads=1"], cwd=HERE, env=env, check=True)


if __name__ == "__main__":
    run()
