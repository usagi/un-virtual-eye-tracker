"""Build a private Windows native ZIP. Never use the installed release directory."""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib
import zipfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "xtask"))
from notices import supplements
import prepare_theme


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def check_payload(payload):
    for name, data in payload.items():
        # Scan ASCII and UTF-16LE strings, including compiler diagnostics in PE files.
        for raw in (data, data.replace(b"\x00", b"")):
            require(not re.search(rb"(?i)(?:[a-z]:[\\/]users[\\/]|/home/|/users/)", raw),
                    f"local profile path in {name}")


UNUIT = {"unuit", "unuit-line", "unuit-canvas", "unuit-text", "unuit-ui", "unuit-d2d"}
TOOLKIT_VERSIONS = {
    "unuit": "2.1.0",
    "unuit-canvas": "3.1.0",
    "unuit-d2d": "2.0.0",
    "unuit-line": "2.1.0",
    "unuit-text": "2.1.0",
    "unuit-ui": "4.2.0",
}
TOOLKIT_NOTICE = "UN-UIT 4.2.0 and un-artdesign-theme 0.4.0 (MIT)"
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"


def verify_unuit():
    prepare_theme.verify()
    verify_public_toolkit()


def verify_public_toolkit():
    require(digest((HERE/"LICENSE.unuit").read_bytes()) == prepare_theme.MIT, "UNUIT MIT text")
    for root, expected in [(HERE, UNUIT), (ROOT, {"unuit", "unuit-d2d"})]:
        packages = tomllib.loads((root/"Cargo.lock").read_text(encoding="utf8"))["package"]
        ui = [p for p in packages if p["name"] == "unuit" or p["name"].startswith("unuit-")]
        require(len(ui) == len(expected) and {p["name"] for p in ui} == expected, "UNUIT package set")
        for p in ui:
            require(p.get("source") == REGISTRY and p["version"] == TOOLKIT_VERSIONS[p["name"]] and
                    re.fullmatch("[0-9a-f]{64}", p.get("checksum", "")), p["name"] + " registry lock")


def notices(tool):
    require(subprocess.check_output([tool, "--version"]).strip() == b"extrude-licenses 2.2.0", "expected 2.2.0")
    data = json.loads(subprocess.check_output([
        tool, "--target", "x86_64-pc-windows-msvc", "--frozen", "-p", HERE,
        "-p", ROOT / "crates/unvet-cli", "-P", "json"]))
    tree = subprocess.check_output(["cargo", "tree", "--manifest-path", HERE / "Cargo.toml",
        "--locked", "-p", "unvet-native", "--edges", "normal", "--prefix", "none"]).decode()
    active = {tuple(line.split()[:2]) for line in tree.splitlines()}
    require(not any(n in {"tauri", "wry", "webkit2gtk", "webview2-com"} for n,v in active), "web dependency")
    covered = {(p["name"], "v"+p["version"]) for p in data}
    local = {"unvet-native"}
    mit = (HERE/"LICENSE.unuit").read_text(encoding="utf8")
    records = [p for p in data if p["name"] in UNUIT]
    for p in records:
        # UNUIT 2 crates other than unuit itself ship no copy of the project's licence.
        p["license_text"] = p["license_text"].strip() or mit
    require({p["name"] for p in records} == UNUIT and all(
        p["version"] == TOOLKIT_VERSIONS[p["name"]] and p["license"] == "MIT" and
        p["license_text"].strip() == mit.strip() for p in records), "UNUIT license inventory")
    require(all(n in local for n,v in active-covered), f"uncovered packages: {active-covered}")
    body = (ROOT/"THIRD_PARTY_NOTICES.md").read_text(encoding="utf8")
    body += "\n\n## " + TOOLKIT_NOTICE + "\n\n" + mit
    theme = [p for p in data if p["name"] == "un-artdesign-theme"]
    require(len(theme) == 1, "theme license inventory")
    main, marker, original = theme[0]["license_text"].partition("--- LICENSE.unuit ---")
    require(theme[0]["version"] == prepare_theme.VERSION
            and theme[0]["license"] == "MIT"
            and marker and original.strip() == mit.strip()
            and main.startswith("--- LICENSE ---")
            and digest((main.removeprefix("--- LICENSE ---").strip() + "\n").encode()) == prepare_theme.LICENSE,
            "theme MIT notice")
    sdk = json.loads((HERE/"unpm.json").read_bytes())["sdk_version"]
    bridge = [p for p in data if p["name"] == "un-packagemanager"]
    require(len(bridge) == 1 and bridge[0]["version"] == sdk and bridge[0]["license"] == "MIT" and
            bridge[0]["license_text"].strip() == (ROOT/"vendor/un-packagemanager/LICENSE").read_text(encoding="utf8").strip(),
            "UNPM bridge license inventory")
    extra = supplements()
    locks = [tomllib.loads((d/"Cargo.lock").read_text(encoding="utf8"))["package"] for d in [ROOT,HERE]]
    ids = {(x["name"],x["version"],x.get("checksum", x.get("source"))) for lock in locks for x in lock}
    shared = {x["name"]: x["license_text"] for x in data if x["name"] in ("winit","error-code")}
    require(shared["winit"].startswith("Apache License") and shared["error-code"].startswith("Boost Software License"), "license text")
    for p in data:
        name, version, license = p["name"], p["version"], p["license"].strip()
        key = name+"@"+version
        p.pop("license_file", None)
        if p["license_text"].strip():
            continue
        if key in extra:
            spec,text = extra[key]
            require((name,version,spec["integrity"]) in ids and spec["license"].strip()==license, key)
        elif name.startswith("unvet-") and license=="MIT":
            text = (ROOT/"LICENSE").read_text(encoding="utf8")
        elif license in ("MIT OR Apache-2.0","EPL-2.0 OR Apache-2.0"):
            text = shared["winit"]
        elif license=="BSL-1.0":
            text = shared["error-code"]
        else:
            raise ValueError("Missing license text for "+key)
        p["license_text"] = text
    result = body.encode()+b"\n\n"+subprocess.check_output([tool,"-i","-","-P","notices-md"], input=json.dumps(data).encode())
    require(not any(t in result.lower().replace(b"\\",b"/") for t in (b":/users/", b"/home/",b"file:///")), "local path")
    print(len(data), "dependency records")
    return result


def build(args):
    verify_unuit()
    version = tomllib.loads((HERE/"Cargo.toml").read_text(encoding="utf8"))["package"]["version"]
    target = ROOT/"target/review/unpm"
    os.environ["CARGO_TARGET_DIR"] = str(target)
    os.chdir(ROOT)
    # Restrict remapping to this packaging process, including dependency builds.
    flags = [f"--remap-path-prefix={Path.home()}=/build",
             f"--remap-path-prefix={ROOT}=/src/unvet"]
    previous = os.environ.get("CARGO_ENCODED_RUSTFLAGS")
    if previous is None:
        previous = "\x1f".join(os.environ.get("RUSTFLAGS", "").split())
    os.environ["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(filter(None, [previous, *flags]))
    require(sys.platform=="win32" and "host: x86_64-pc-windows-msvc" in subprocess.check_output(["rustc","-vV"]).decode(), "Windows x64 required")
    for manifest, package in [(HERE/"Cargo.toml","unvet-native"),(ROOT/"Cargo.toml","unvet-cli")]:
        subprocess.run(["cargo","build","--locked","--release","--manifest-path",manifest,"-p",package],check=True)
    binary = target/"release"
    payload = {"unvet.exe": (binary/"unvet.exe").read_bytes(),
               "unvet-cli.exe": (binary/"unvet-cli.exe").read_bytes(),
               "LICENSE": (ROOT/"LICENSE").read_bytes(),
               "THIRD_PARTY_NOTICES.md": notices(args.extrude),
               "README.md": (HERE/"README.md").read_bytes()}
    with tempfile.TemporaryDirectory(dir=target, prefix="native-shims-") as tmp:
        for name, src in [("NPClient.dll","npclient64_shim"),("NPClient64.dll","npclient64_shim"),
                          ("TrackIR.exe","trackir_dummy"),("unvet-uninstall-compatible-layers.exe","uninstall_compatible_layers")]:
            output = Path(tmp)/name
            subprocess.run(["rustc","--crate-name",output.stem.replace("-","_"),"--crate-type",
                "cdylib" if output.suffix==".dll" else "bin","--edition=2021","--target","x86_64-pc-windows-msvc",
                ROOT/f"apps/desktop/src-tauri/src/{src}.rs","-C","opt-level=2","-Clink-arg=/Brepro",*flags,"-o",output],check=True)
            payload[name]=output.read_bytes()
    check_payload(payload)
    path = args.output.resolve()
    with zipfile.ZipFile(path,"x",compression=zipfile.ZIP_DEFLATED,compresslevel=3) as z:
        for name,data in payload.items():
            z.writestr("UNVET/"+name,data)
    with zipfile.ZipFile(path) as z:
        require(z.testzip() is None and len(z.namelist())==len(payload), "ZIP readback")
    print(version, path, digest(path.read_bytes()))


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--extrude",required=True,type=Path)
    parser.add_argument("output",type=Path)
    opts=parser.parse_args()
    opts.output=opts.output.resolve()
    opts.extrude=opts.extrude.resolve()
    build(opts)
