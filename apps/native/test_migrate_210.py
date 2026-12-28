"""Windows offline acceptance for UNPM's rehearsal-only migrate-210 command."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib
import zipfile

from package import ROOT, digest, require

OLD = ROOT / "release-packages/unvet-2.1.0.zip"
OLD_SHA = "c20fb41eff52a299fdbd287ff690da5f59529110e54b0d39901393a6b136f48c"
DLL = "unvet_desktop_lib.dll"
BACKUP = ".unpm-backup-2.1.0"
CONFIG = "config/unvet.toml"
PROFILE = """# 設定を維持
config_version=2
[input]
source="vmc_osc"
vmc_osc_port=41235 # preserved
[output]
enabled=false
backend="mouse"
[mapping_profiles]
active="ats"
[mapping_profiles.ats]
yaw_sensitivity=2.5
invert_output_pitch=true
[runtime]
locale="ja-JP"
hotkey_recalibrate=""
hotkey_toggle=""
hotkey_undo_center=""
future=42
""".replace("\n", "\r\n").encode()


def legacy(root):
    require(digest(OLD.read_bytes()) == OLD_SHA, "2.1.0 archive mismatch")
    root.mkdir()
    with zipfile.ZipFile(OLD) as src:
        for name in src.namelist():
            if not name.endswith("/"):
                (root / Path(name).name).write_bytes(src.read(name))
    old = snapshot(root)
    require(len(old) == 10 and DLL in old, "legacy file set")
    for name, data in [(CONFIG, PROFILE), ("config/別名.toml", b"# other"),
                       ("logs/test.txt", b"log"), ("unvet_desktop_lib.old", b"do not overwrite"),
                       ("extension.dll", b"user data"), ("メモ.txt", b"notes")]:
        path = root / name
        path.parent.mkdir(exist_ok=True)
        path.write_bytes(data)
    return old


def snapshot(root):
    return {f.relative_to(root).as_posix(): digest(f.read_bytes())
            for f in root.rglob("*") if f.is_file()}


def result_files(root):
    files = snapshot(root)
    # UNPM reserves this zero-length process lock even after rollback.
    if ".unpm.lock" in files:
        require(files.pop(".unpm.lock") == digest(b""), "unexpected lock contents")
    return files


def feed(profile, package):
    releases = profile / "releases"
    releases.mkdir()
    # What UNPM remembers about the product after it has read the catalog.
    known = profile / "UNPackageManager/catalog-v1"
    known.mkdir(parents=True)
    product = tomllib.loads((ROOT / "unpm-catalog.toml").read_text(encoding="utf8"))
    (known / "binding-unvet.json").write_text(json.dumps(dict(
        repo="usagi/un-virtual-eye-tracker", repository_id=1, product=product)), encoding="utf8")
    data = package.read_bytes()
    with zipfile.ZipFile(package) as z:
        version = json.loads(z.read(next(n for n in z.namelist() if n.endswith("/un-package.json"))))["version"]
    require(package.name == f"unvet-{version}-windows-x86_64.zip", "package filename")
    tag = "v" + version
    (releases / package.name).write_bytes(data)
    info = dict(tag_name=tag, draft=False, prerelease="-" in version, immutable=True,
                assets=[dict(name=package.name, size=len(data), state="uploaded", digest="sha256:" + digest(data))])
    (releases / "releases.json").write_text(json.dumps([info]), encoding="utf8")
    return releases, tag


def check_result(root, package, before, old):
    expected = {k: v for k, v in before.items() if k not in old}
    expected.update({BACKUP + "/" + k: v for k, v in old.items()})
    with zipfile.ZipFile(package) as z:
        for n in z.namelist():
            expected[Path(n).name] = digest(z.read(n))
        meta = json.loads(z.read(next(n for n in z.namelist() if n.endswith("/un-package.json"))))
    after = result_files(root)
    # UNPM may write its own list again on one line; the content has to stay the same.
    require(json.loads((root / "un-package.json").read_bytes()) == meta, "manifest changed")
    expected.pop("un-package.json")
    after.pop("un-package.json")
    require(expected == after, str(sorted(k for k in set(expected) | set(after)
                                          if expected.get(k) != after.get(k))))
    require(not (root / DLL).exists(), "legacy DLL still active")


def run_case(tool, package, case, base):
    with tempfile.TemporaryDirectory(dir=base) as tmp:
        profile = Path(tmp)
        root = profile / "マイ アプリ 2.1"
        old = legacy(root)
        releases, tag = feed(profile, package)
        env = dict(os.environ, LOCALAPPDATA=tmp, APPDATA=tmp, TEMP=tmp, TMP=tmp)
        cmd = [tool, "--migrate-210", root, releases, tag]
        if case in ("rollback", "partial"):
            cmd.append("--fail-after-dll" if case == "rollback" else "--fail-after-install")
        if case == "collision":
            (root / BACKUP).mkdir()
            (root / BACKUP / "memo").write_bytes(b"retain")
        if case == "unknown":
            (root / DLL).write_bytes(b"not the original")
        if case == "corrupt":
            (releases / package.name).write_bytes(b"bad")
        if case == "missing":
            (root / "unvet-cli.exe").unlink()
        if case == "fresh-profile":
            (root / CONFIG).unlink()
        before = snapshot(root)
        lock = None
        if case == "locked":
            import ctypes as c
            from ctypes import wintypes as w
            kernel = c.WinDLL("kernel32", use_last_error=True)
            create = kernel.CreateFileW
            create.argtypes = [w.LPCWSTR, w.DWORD, w.DWORD, w.LPVOID, w.DWORD, w.DWORD, w.HANDLE]
            create.restype = w.HANDLE
            lock = create(str(root / DLL), 0x80000000, 1, None, 3, 0, None)
            require(lock != w.HANDLE(-1).value, "lock failed")
        try:
            result = subprocess.run(cmd, cwd=tmp, env=env, capture_output=True, timeout=40)
        finally:
            if lock:
                kernel.CloseHandle(w.HANDLE(lock))
        ok = case in ("upgrade", "fresh-profile")
        msg = (result.stderr or result.stdout).decode("utf8", "replace").replace(tmp, "<trial>")
        require((result.returncode == 0) == ok, case + ": " + msg)
        if ok:
            check_result(root, package, before, old)
        else:
            require(result_files(root) == before, case + " changed files")
            require(not (root / BACKUP).exists() or case == "collision", "stale backup")
        reason = {"unknown": DLL, "locked": "os error 32", "collision": BACKUP,
                  "missing": "unvet-cli.exe", "corrupt": "SHA-256"}.get(case)
        if reason:
            require(reason in msg, case + " unexpected rejection: " + msg)
        if case in ("rollback", "partial"):
            fault = "injected after DLL backup" if case == "rollback" else "injected after installing four files"
            require(fault in msg and "2.1.0 に復元しました" in msg, "wrong failure point: " + msg)
            subprocess.run(cmd[:-1], cwd=tmp, env=env, check=True, timeout=40)
            check_result(root, package, before, old)
        print("PASS", case, msg.strip()[:200], flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tool", type=Path)
    parser.add_argument("package", type=Path)
    args = parser.parse_args()
    base = ROOT / "target/review"
    for scenario in ["upgrade", "rollback", "partial", "unknown", "locked", "collision", "missing", "corrupt", "fresh-profile"]:
        run_case(args.tool.resolve(), args.package.resolve(), scenario, base)
