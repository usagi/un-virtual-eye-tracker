"""Check UNVET release media and print the GitHub Release body. No network or writes."""
import re
import struct
import sys
import tomllib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from release_check import ROOT, FILES, digest, require


def check():
    version = tomllib.loads((ROOT / "apps/native/Cargo.toml").read_text("utf8"))["package"]["version"]
    folder = ROOT / "docs/releases" / version
    notes = folder / "README.md"
    catalog = tomllib.loads((ROOT / "unpm-catalog.toml").read_text("utf8"))
    platform = catalog["platform"]["windows-x86_64"]
    require(catalog["id"] == "unvet" and catalog["schema"] == 1, "catalog identity")
    require(platform["package-schema"] == 2 and platform["directory"] == "UNVET"
            and platform["executable"] == "unvet.exe", "catalog platform")
    require(set(platform["files"]) == FILES and len(platform["files"]) == len(FILES), "catalog files")
    for asset in catalog["media"]:
        path = ROOT / asset["path"]
        require(path.resolve().is_relative_to(ROOT) and digest(path.read_bytes()) == asset["sha256"],
                f"catalog media {path}")
    ogp = (ROOT / "docs/images/ogp.png").read_bytes()
    require(ogp.startswith(b"\x89PNG\r\n\x1a\n") and struct.unpack(">II", ogp[16:24]) == (1280, 640),
            "social preview")
    repo = "usagi/un-virtual-eye-tracker"
    tag = version
    links = re.compile(r"(\]\()([^)]+)(\))")
    def render(source):
        def rewrite(match):
            target = match[2]
            if target.startswith(("https://", "http://", "#")):
                return match[0]
            file = (source.parent / target.split("#")[0]).resolve()
            require(file.is_relative_to(ROOT) and file.exists(), f"{source.name}: {target}")
            name = file.relative_to(ROOT).as_posix()
            if file.suffix == ".png":
                url = f"https://raw.githubusercontent.com/{repo}/{tag}/{name}"
            else:
                url = f"https://github.com/{repo}/blob/{tag}/{name}"
            if "#" in target:
                url += "#" + target.split("#", 1)[1]
            return f"]({url})"
        return links.sub(rewrite, source.read_text("utf8"))

    for source in ("README.md", "README.en.md", "docs/index.md", "docs/migration-2.2.md"):
        render(ROOT / source)
    body = render(notes)
    require(f"unvet-{version}-windows-x86_64.zip" in body, "download name")
    return body


if __name__ == "__main__":
    print(check(), end="")
