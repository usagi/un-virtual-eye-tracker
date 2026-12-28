"""Offline UNVET Windows release. Never publish or edit a user's installation."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib
import zipfile

from package import HERE, ROOT, check_payload, digest, require

MANAGER = "un-packagemanager.exe"
META = "un-package.json"
NOTICES = "THIRD_PARTY_NOTICES.md"
FILES = {"unvet.exe", "unvet-cli.exe", "TrackIR.exe", "NPClient.dll", "NPClient64.dll",
         "unvet-uninstall-compatible-layers.exe", "README.md", "LICENSE", NOTICES}


def inputs(bundle):
    pin = json.loads((HERE / "unpm.json").read_bytes())
    manager = bundle / MANAGER
    appendix = (bundle / "UNPM-NOTICES.md").read_bytes()
    require(digest(manager.read_bytes()) == pin["sha256"], "unexpected manager")
    require(digest(appendix) == pin["notices_sha256"], "unexpected manager notices")
    check_payload({MANAGER: manager.read_bytes(), "UNPM-NOTICES.md": appendix})
    return pin, manager, appendix.decode("utf-8-sig")


def assemble(standalone, bundle, output, version):
    pin, manager, appendix = inputs(bundle)
    with zipfile.ZipFile(standalone) as src:
        require(len(src.namelist()) == len(FILES) and
                set(src.namelist()) == {"UNVET/" + n for n in FILES}, "unexpected native stage")
        payload = {n: src.read("UNVET/" + n) for n in FILES}
    text = payload["README.md"].decode()
    require("Windows x64 / " + version + "。" in text, "README version mismatch")
    intro, instructions = text.split("1. ゲームと UNVET", 1)
    instructions = instructions[instructions.index("2. UNM "):].split("元の版に戻すには")[0]
    payload["README.md"] = (intro + (HERE / "managed-install.md").read_text(encoding="utf8").rstrip()
                            + "\n" + instructions).encode()
    payload[NOTICES] += ("\n\n## UNPM " + pin["version"] + "\n\n" + appendix).encode()
    check_payload(payload)
    output.mkdir(parents=True, exist_ok=True)
    name = f"unvet-{version}-windows-x86_64.zip"
    dest = output / name
    require(not dest.exists(), "output exists")
    with tempfile.TemporaryDirectory(dir=output) as tmp:
        stage = Path(tmp) / "stage"
        stage.mkdir()
        for n, data in payload.items():
            (stage / n).write_bytes(data)
        subprocess.run(["cargo", "run", "--locked", "--offline", "--release", "-p", "xtask",
                        "--", "pack-native", "--stage", stage, "--manager", manager,
                        "--output-dir", tmp, "--version", version], cwd=ROOT, check=True)
        package = Path(tmp) / name
        payload[MANAGER] = manager.read_bytes()
        require(digest(payload[MANAGER]) == pin["sha256"], "manager changed")
        prefix = f"unvet-{version}/"
        with zipfile.ZipFile(package) as z:
            require(len(z.namelist()) == len(payload)+1, "unexpected archive size")
            meta = json.loads(z.read(prefix + META))
            require(meta == dict(schema=2, id="unvet", repository="usagi/un-virtual-eye-tracker",
                                 target="x86_64-pc-windows-msvc", version=version, manager=pin["version"],
                                 files={n: digest(data) for n, data in payload.items()}), "invalid manifest")
            for n, data in payload.items():
                require(z.read(prefix + n) == data, "content mismatch: " + n)
        # Same-volume rename on Windows refuses an existing destination.
        package.rename(dest)
    print(dest, digest(dest.read_bytes()))
    return dest


if __name__ == "__main__":
    import sys
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bundle", required=True, type=Path)
    parser.add_argument("--extrude", required=True, type=Path)
    parser.add_argument("--output-dir", required=True, type=Path)
    args = parser.parse_args()
    version = tomllib.loads((HERE/"Cargo.toml").read_text(encoding="utf8"))["package"]["version"]
    if os.environ.get("GITHUB_REF_TYPE") == "tag":
        require(os.environ.get("GITHUB_REF_NAME") == version, "tag differs from native version")
    bundle = args.bundle.resolve()
    output = args.output_dir.resolve()
    inputs(bundle)
    output.mkdir(parents=True, exist_ok=True)
    os.environ["CARGO_TARGET_DIR"] = str(ROOT/"target/review/unpm")
    os.environ["CARGO_NET_OFFLINE"] = "true"
    with tempfile.TemporaryDirectory(dir=output) as tmp:
        native = Path(tmp)/"native.zip"
        subprocess.run([sys.executable, "-B", "-X", "utf8", HERE/"package.py", "--extrude",
                        args.extrude.resolve(), native], check=True)
        assemble(native, bundle, output, version)
