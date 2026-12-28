"""Offline checks for the Windows native release and its pinned UNPM inputs."""
import argparse
import json
import re
import struct
import tomllib
import zipfile
from pathlib import Path

from managed import MANAGER, META, NOTICES, FILES, inputs
from package import HERE, ROOT, TOOLKIT_NOTICE, TOOLKIT_VERSIONS, verify_public_toolkit, check_payload, digest, require

PINS = {"un-packagemanager.exe": "sha256", "UNPM-NOTICES.md": "notices_sha256"}
BRIDGES = {"un-packagemanager": "sdk_version", "unpm-build": "build_version"}
SECRETS = re.compile(rb"-----BEGIN (?:RSA |OPENSSH |EC )?PRIVATE KEY-----|ghp_[A-Za-z0-9]{36}|github_pat_[A-Za-z0-9_]{60,}|AKIA[A-Z0-9]{16}")


def toml(path):
    return tomllib.loads(path.read_text(encoding="utf8"))


def prepare(source, destination):
    """Read only the two required members. Never extract paths supplied by the ZIP."""
    pin = json.loads((HERE / "unpm.json").read_bytes())
    require(digest(source.read_bytes()) == pin["zip_sha256"], "UNPM ZIP mismatch")
    selected = {}
    with zipfile.ZipFile(source) as z:
        for entry in z.infolist():
            name = entry.filename.replace("\\", "/").split("/")[-1]
            if name not in PINS:
                continue
            require(name not in selected and entry.file_size <= 128 * 1024**2, name)
            data = z.read(entry)
            require(digest(data) == pin[PINS[name]], "UNPM input mismatch: " + name)
            selected[name] = data
    require(selected.keys() == PINS.keys(), "missing UNPM inputs")
    check_payload(selected)
    destination.mkdir(parents=True, exist_ok=False)
    for name, data in selected.items():
        (destination / name).write_bytes(data)
    inputs(destination)


def source_check(*, local_candidate=False):
    import prepare_theme
    prepare_theme.verify()
    return public_sources(local_candidate=local_candidate)


def public_sources(*, local_candidate=False):
    version = toml(HERE / "Cargo.toml")["package"]["version"]
    pin = json.loads((HERE / "unpm.json").read_bytes())
    require(re.fullmatch(r"\d+\.\d+\.\d+(?:-[a-zA-Z0-9.-]+)?", version), "invalid version")
    require(all(re.fullmatch("[a-f0-9]{64}", pin[k]) for k in (*PINS.values(), "zip_sha256")), "bad pin")
    require("Windows x64 / " + version + "。" in (HERE / "README.md").read_text(encoding="utf8"), "README version")
    verify_public_toolkit()
    for base in [ROOT / "vendor/un-packagemanager", ROOT / "vendor/unpm-build"]:
        for row in (base / "SHA256SUMS").read_text(encoding="utf8").splitlines():
            expected, name = row.split(maxsplit=1)
            require(digest((base / name).read_bytes()) == expected.lower(), name)
    cli_version = toml(ROOT / "Cargo.toml")["workspace"]["package"]["version"]
    require(any(p["name"] == "unvet-cli" and p["version"] == cli_version
                for p in toml(ROOT / "Cargo.lock")["package"]), "unvet-cli")
    for base, owner, bridge in [
        (HERE, HERE, "un-packagemanager"),
        (ROOT, ROOT / "xtask", "unpm-build"),
        (ROOT, ROOT / "apps/desktop/src-tauri", "un-packagemanager"),
    ]:
        packages = toml(base / "Cargo.lock")["package"]
        manifest = toml(owner / "Cargo.toml")
        product = manifest["package"]["name"]
        require(any(p["name"] == product and bridge in p.get("dependencies", [])
                    and (base != HERE or p["version"] == version) for p in packages),
                product + " missing locked " + bridge)
        require(cli_version == version, "CLI version")
        require(re.fullmatch(r"[1-9]\d*\.\d+\.\d+", pin["version"]), "development manager")
        dep = manifest["dependencies"][bridge]
        exact = dep if isinstance(dep, str) else dep["version"]
        require(re.fullmatch(r"=[1-9]\d*\.\d+\.\d+", exact), bridge + " exact version")
        matches = [p for p in packages if p["name"] == bridge]
        require(len(matches) == 1 and matches[0]["version"] == exact[1:] == pin[BRIDGES[bridge]],
                bridge + " SDK version mismatch")
        if local_candidate:
            path = ROOT / "vendor" / bridge
            require(isinstance(dep, dict) and "path" in dep and
                    (owner / dep["path"]).resolve() == path.resolve() and
                    "source" not in matches[0] and
                    toml(path / "Cargo.toml")["package"]["version"] == pin[BRIDGES[bridge]],
                    bridge + " local snapshot mismatch")
        else:
            require((isinstance(dep, str) or not ({"path", "git", "registry"} & dep.keys())) and
                    matches[0].get("source") == "registry+https://github.com/rust-lang/crates.io-index" and
                    re.fullmatch("[0-9a-f]{64}", matches[0].get("checksum", "")),
                    bridge + " must be locked from crates.io for public distribution")
    return version, pin


def audit(path, *, local_candidate=False):
    version, pin = source_check(local_candidate=local_candidate)
    prefix = f"unvet-{version}/"
    require(path.name == f"unvet-{version}-windows-x86_64.zip" and path.stat().st_size <= 128 * 1024**2, "asset")
    expected = FILES | {MANAGER, META}
    with zipfile.ZipFile(path) as z:
        require(len(z.infolist()) == len(expected) and
                set(z.namelist()) == {prefix + n for n in expected}, "unexpected contents")
        require(sum(i.file_size for i in z.infolist()) <= 256 * 1024**2, "oversized payload")
        payload = {n: z.read(prefix + n) for n in expected}
    check_payload(payload)
    for name, data in payload.items():
        require(not SECRETS.search(data.replace(b"\0", b"")), "credential marker: " + name)
        if name.endswith((".exe", ".dll")):
            offset = struct.unpack_from("<I", data, 60)[0]
            require(data[:2] == b"MZ" and data[offset:offset+6] == b"PE\0\0\x64\x86", "expected AMD64: " + name)
    manifest = json.loads(payload.pop(META))
    require(manifest == dict(schema=2, id="unvet", repository="usagi/un-virtual-eye-tracker",
                             target="x86_64-pc-windows-msvc", version=version, manager=pin["version"],
                             files={n: digest(b) for n, b in payload.items()}), "manifest mismatch")
    require(digest(payload[MANAGER]) == pin["sha256"], "manager mismatch")
    require(payload["LICENSE"] == (ROOT / "LICENSE").read_bytes(), "license")
    notices = payload[NOTICES].decode()
    marker = "\n\n## UNPM " + pin["version"] + "\n\n"
    require(marker in notices and ("## " + TOOLKIT_NOTICE + "\n\n" +
            (HERE / "LICENSE.unuit").read_text(encoding="utf8")) in notices, "notices")
    product = notices.split(marker, 1)[0]
    require(f'### un-packagemanager {pin["sdk_version"]} — `MIT`' in product, "UNPM SDK notice")
    for crate, toolkit_version in TOOLKIT_VERSIONS.items():
        require(f"### {crate} {toolkit_version} — `MIT`" in product, crate + " missing notice")
    appendix = notices.split(marker, 1)[1].encode()
    require(pin["notices_sha256"] in (digest(appendix), digest(b"\xef\xbb\xbf" + appendix)), "manager notices mismatch")
    readme = payload["README.md"].decode()
    require("Windows x64 / " + version + "。" in readme and "UNPM" in readme and
            "更新マネージャーを同梱していません" not in readme, "managed instructions")
    return digest(path.read_bytes()) + "  " + path.name


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prepare", type=Path)
    parser.add_argument("--destination", type=Path)
    parser.add_argument("--package", type=Path)
    parser.add_argument("--local-candidate", action="store_true",
                        help="verify the private vendored SDK build only, never for publication")
    args = parser.parse_args()
    if args.local_candidate:
        require(not args.prepare, "use approved manager pins for preparation")
        print("Private candidate only (vendored SDK)")
    if args.prepare:
        require(args.destination and not args.package, "specify an empty destination path")
        prepare(args.prepare, args.destination)
    elif args.package:
        print(audit(args.package, local_candidate=args.local_candidate))
    else:
        print("Source checks passed", source_check(local_candidate=args.local_candidate)[0])
