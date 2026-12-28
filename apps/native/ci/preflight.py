"""Public release inputs only. Does not build or approve a release."""
from pathlib import Path
import os
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import release_check as rc

version, _ = rc.public_sources()
rc.inputs(Path(sys.argv[1]))
if os.environ.get("GITHUB_REF_TYPE") == "tag":
    rc.require(os.environ["GITHUB_REF_NAME"] == version, "native release tag")
print("Public input checks passed", version)
