"""No network, local installation, or real manager required."""
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

import managed
import prepare_theme
import package
import release_check as rc


class PublicTests(unittest.TestCase):
    def test_private_and_public_sources_do_not_mix(self):
        dep = rc.toml(rc.HERE / "Cargo.toml")["dependencies"]["un-packagemanager"]
        local = isinstance(dep, dict) and "path" in dep
        version, pin = rc.public_sources(local_candidate=local)
        self.assertEqual(dep["version"] if isinstance(dep, dict) else dep, "=" + pin["sdk_version"])
        with self.assertRaises(ValueError):
            rc.public_sources(local_candidate=not local)


    def test_manager_version_cannot_replace_sdk_pin(self):
        read = rc.toml
        def wrong_pin(path):
            data = read(path)
            if path == rc.ROOT / "xtask/Cargo.toml":
                data["dependencies"]["unpm-build"] = "=1.0.0"
            return data
        with patch.object(rc, "toml", wrong_pin), self.assertRaisesRegex(ValueError, "SDK version mismatch"):
            rc.public_sources()


class ToolkitTests(unittest.TestCase):
    def test_theme_rejects_local_override_and_wrong_checksum(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            manifest = (rc.HERE / "Cargo.toml").read_text("utf8")
            lock = (rc.HERE / "Cargo.lock").read_text("utf8")
            with patch.object(prepare_theme, "HERE", base):
                (base / "Cargo.toml").write_text(manifest, encoding="utf8")
                (base / "Cargo.lock").write_text(lock, encoding="utf8")
                prepare_theme.verify()
                (base / "Cargo.toml").write_text(manifest.replace(
                    '"=' + prepare_theme.VERSION + '"', '{ path = "replacement" }'), encoding="utf8")
                with self.assertRaisesRegex(ValueError, "theme registry lock"):
                    prepare_theme.verify()
                (base / "Cargo.toml").write_text(manifest, encoding="utf8")
                (base / "Cargo.lock").write_text(lock.replace(prepare_theme.CHECKSUM, "0" * 64), encoding="utf8")
                with self.assertRaisesRegex(ValueError, "theme registry lock"):
                    prepare_theme.verify()

    def test_theme_requires_lock(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            (base / "Cargo.toml").write_bytes((rc.HERE / "Cargo.toml").read_bytes())
            with patch.object(prepare_theme, "HERE", base), self.assertRaises(FileNotFoundError):
                prepare_theme.verify()

    def test_reject_path_toolkit_and_changed_mit(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            mit = (package.HERE / "LICENSE.unuit").read_bytes()
            lock = (package.HERE / "Cargo.lock").read_text(encoding="utf8")
            with patch.object(package, "HERE", base):
                (base / "LICENSE.unuit").write_bytes(mit + b"changed")
                with self.assertRaisesRegex(ValueError, "MIT"):
                    package.verify_unuit()
                (base / "LICENSE.unuit").write_bytes(mit)
                first, suffix = lock.split('name = "unuit"', 1)
                changed = suffix.replace(package.REGISTRY, "path", 1)
                (base / "Cargo.lock").write_text(first + 'name = "unuit"' + changed, encoding="utf8")
                with self.assertRaisesRegex(ValueError, "registry lock"):
                    package.verify_unuit()


class InputTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.source = self.root / "input.zip"
        self.dest = self.root / "staged"
        self.pair = {rc.MANAGER: b"test binary", "UNPM-NOTICES.md": b"test license"}
        pin = {key: rc.digest(self.pair[name]) for name, key in rc.PINS.items()}
        (self.root / "unpm.json").write_text(json.dumps(pin))
        for module in (rc, managed):
            override = patch.object(module, "HERE", self.root)
            override.start()
            self.addCleanup(override.stop)

    def stage(self, files):
        with ZipFile(self.source, "w") as z:
            for name, data in files.items():
                z.writestr("nested/" + name, data)
        path = self.root / "unpm.json"
        pin = json.loads(path.read_bytes())
        pin["zip_sha256"] = rc.digest(self.source.read_bytes())
        path.write_text(json.dumps(pin))
        rc.prepare(self.source, self.dest)

    def test_reject_repacked_archive(self):
        self.stage(self.pair)
        with self.source.open("ab") as archive:
            archive.write(b"modified")
        with self.assertRaisesRegex(ValueError, "ZIP mismatch"):
            rc.prepare(self.source, self.root / "other")

    def test_allowlist(self):
        self.stage({**self.pair, "../other.exe": b"extra"})
        self.assertEqual({p.name: p.read_bytes() for p in self.dest.iterdir()}, self.pair)

    def test_reject_unapproved_pair(self):
        for name in self.pair:
            for files in ({name: self.pair[name]}, {**self.pair, name: b"different"},
                          {**self.pair, "other/" + name: self.pair[name]}):
                with self.subTest(names=list(files)), self.assertRaises(ValueError):
                    self.stage(files)
                self.assertFalse(self.dest.exists())

    def test_no_overwrite(self):
        self.dest.mkdir()
        with self.assertRaises(FileExistsError):
            self.stage(self.pair)


if __name__ == "__main__":
    unittest.main()
