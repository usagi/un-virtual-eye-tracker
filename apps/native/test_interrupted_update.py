"""Offline Windows test. Terminate only the rehearsal subprocess after its pause handshake."""
import argparse
import os
import subprocess
import tempfile
import time
import zipfile
from pathlib import Path

import test_migrate_210 as m
from package import ROOT, digest, require


def unpack(package, root):
    with zipfile.ZipFile(package) as z:
        for member in z.namelist():
            (root / Path(member).name).write_bytes(z.read(member))


class Trial:
    def __init__(self, profile, tool, package, prior=None):
        self.profile = profile
        self.root = profile / "運転席 2.1"
        self.tool = tool
        self.package = package
        self.old = m.legacy(self.root)
        if prior:
            # Preserve the original 2.1.0 backup in a later managed update.
            backup = self.root / m.BACKUP
            backup.mkdir()
            for name in self.old:
                (self.root / name).rename(backup / name)
            unpack(prior, self.root)
        self.before = m.snapshot(self.root)
        self.env = dict(os.environ, LOCALAPPDATA=str(profile), APPDATA=str(profile),
                        TEMP=str(profile), TMP=str(profile))
        self.env.pop("UNPM_PAUSE_AT", None)
        releases, tag = m.feed(profile, package)
        self.update = ["--apply" if prior else "--migrate-210", self.root, releases, tag]
        self.recover = ["--recover-all"]

    def invoke(self, args, pause=None, expect_ok=True):
        env = self.env.copy()
        if pause:
            env["UNPM_PAUSE_AT"] = pause
        log = self.profile / "rehearsal.log"
        with log.open("wb") as output:
            child = subprocess.Popen([self.tool, *args], cwd=self.profile, env=env, stdout=output,
                                     stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW)
            try:
                if pause:
                    stop = time.monotonic() + 30
                    while child.poll() is None and time.monotonic() < stop:
                        if ("PAUSED " + pause).encode() in log.read_bytes().splitlines():
                            child.kill()
                            require(child.wait(10) != 0, "process exited normally")
                            return
                        time.sleep(.025)
                    raise RuntimeError(f"missed pause {pause}: {log.read_bytes()!r}")
                status = child.wait(40)
                require((status == 0) == expect_ok, f"exit {status}: {log.read_bytes()!r}")
            finally:
                if child.poll() is None:
                    child.kill()
                    child.wait(10)

    def verify(self, new):
        require(not (self.root / ".unpm-transaction").exists(), "pending transaction")
        if new:
            m.check_result(self.root, self.package, self.before, self.old)
        else:
            files = m.result_files(self.root)
            require(files == self.before, "failed rollback: " + str(sorted(
                n for n in files.keys() | self.before.keys() if files.get(n) != self.before.get(n))))


def exercise(trial, phase):
    restoring = phase == "restore:1"
    trial.invoke(trial.update, "new:4" if restoring else phase)
    require((trial.root / ".unpm-transaction").is_dir(), "no interrupted transaction")
    if restoring:
        trial.invoke(trial.recover, phase)
    committed = phase in ("committed", "verified", "backup")
    trial.invoke(trial.recover)
    trial.verify(committed)
    trial.invoke(trial.recover)
    trial.verify(committed)
    if not committed:
        trial.invoke(trial.update)
        trial.verify(True)


def interrupted_writes(trial, damage):
    # Only modify disposable copies. A damaged journal must not silently choose a version.
    phase = "committed" if damage == "committed" else "new:4"
    trial.invoke(trial.update, phase)
    tx = trial.root / ".unpm-transaction"
    paths = {"committed": tx / "committed", "ready": tx / "ready",
             "plan": tx / "plan-v2.json", "binary": trial.root / "NPClient64.dll",
             "ticket": next((trial.profile / "UNPackageManager/recovery-v2").glob("*.json"))}
    path = paths[damage]
    original = path.read_bytes()
    require(len(original) > 1, "expected a nonempty file")
    path.write_bytes(original[:len(original) // 2])
    broken = m.snapshot(trial.root)
    trial.invoke(trial.recover, expect_ok=False)
    require(m.snapshot(trial.root) == broken and path.read_bytes() == original[:len(original) // 2],
            "changed files despite ambiguous recovery state")
    # Restore the known bytes in the test fixture to prove the transaction remains retryable.
    path.write_bytes(original)
    trial.invoke(trial.recover)
    trial.verify(phase == "committed")


def simultaneous(base, tool, package, prior):
    # Share only the account's discovery directory. The two installs need opposite decisions.
    a, b = base / "A", base / "B"
    a.mkdir()
    b.mkdir()
    migration = Trial(a, tool, package)
    update = Trial(b, tool, package, prior)
    update.env["LOCALAPPDATA"] = str(a)
    migration.invoke(migration.update, "new:4")
    update.invoke(update.update, "committed")
    tickets = a / "UNPackageManager/recovery-v2"
    require(len(list(tickets.glob("*.json"))) == 2, "missing independent recovery records")
    for _ in range(2):
        migration.invoke(migration.recover)
        migration.verify(False)
        update.verify(True)
        require(not list(tickets.glob("*.json")), "stale recovery record")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tool", type=Path)
    parser.add_argument("package", type=Path)
    parser.add_argument("prior", type=Path)
    args = parser.parse_args()
    for path in (args.tool, args.package, args.prior):
        print(path.name, digest(path.read_bytes()), flush=True)
    for prior in (None, args.prior.resolve()):
        phases = ["prepared", "old:1", "old:10", "new:1", "new:4", "installed", "committed", "verified", "restore:1"]
        if not prior:
            phases.append("backup")
        for phase in phases:
            with tempfile.TemporaryDirectory(dir=ROOT / "target/review") as temp:
                case = Trial(Path(temp), args.tool.resolve(), args.package.resolve(), prior)
                print(case.update[0], phase, end=" ", flush=True)
                exercise(case, phase)
                print("PASS", flush=True)

        for name in ["ready", "committed", "plan", "ticket", "binary"]:
            with tempfile.TemporaryDirectory(dir=ROOT / "target/review") as temp:
                case = Trial(Path(temp), args.tool.resolve(), args.package.resolve(), prior)
                print(case.update[0], "truncated", name, end=" ", flush=True)
                interrupted_writes(case, name)
                print("PASS", flush=True)
    with tempfile.TemporaryDirectory(dir=ROOT / "target/review") as temp:
        simultaneous(Path(temp), args.tool.resolve(), args.package.resolve(), args.prior.resolve())
        print("independent recovery decisions PASS", flush=True)
