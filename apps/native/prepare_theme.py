"""Check the published theme in the release manifest and lockfile."""
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
VERSION = "0.4.0"
MIT = "e4f63b890eb0d722bbe70e6db941ec0e125d4b837cda8f0a5160d3918f8aaf9f"
LICENSE = "f1071c66d61ea282a62e867d90ede04c6817d0bdd9a48020eee11511eded1703"
CHECKSUM = "b95ce7828b3009ff3e94e60010fbf1ef621d5ff36235f2eb46669368b2500a01"


def verify():
    key = "un-artdesign-theme"
    manifest = tomllib.loads((HERE / "Cargo.toml").read_text("utf8"))
    packages = tomllib.loads((HERE / "Cargo.lock").read_text("utf8"))["package"]
    theme = [p for p in packages if p["name"] == key]
    if (manifest["dependencies"].get(key) != "=" + VERSION or len(theme) != 1
            or theme[0]["version"] != VERSION or theme[0].get("checksum") != CHECKSUM
            or theme[0].get("source") != "registry+https://github.com/rust-lang/crates.io-index"):
        raise ValueError("theme registry lock")


if __name__ == "__main__":
    verify()
