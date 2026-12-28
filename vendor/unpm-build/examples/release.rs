//! Copy into a product's examples/ directory and replace its file allow-list.
use std::path::PathBuf;
use unpm_build::{Manager, Package, Version, versioning};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut a = std::env::args().skip(1);
    let stage = PathBuf::from(a.next().ok_or("expected staging directory")?);
    let out = PathBuf::from(a.next().ok_or("expected output directory")?);
    let exe = PathBuf::from(a.next().ok_or("expected manager exe")?);
    let sha = a.next().ok_or("expected pinned manager SHA-256")?;
    let manager_version = a.next().ok_or("expected manager version")?.parse()?;
    let history = a
        .map(|v| v.strip_prefix('v').unwrap_or(&v).parse())
        .collect::<Result<Vec<Version>, _>>()?;
    let version = versioning::next(&history, "minor", "alpha")?;
    let pkg = Package {
        id: "unvet",
        repository: "usagi/un-virtual-eye-tracker",
        target: "x86_64-pc-windows-msvc",
        version,
        manager: Manager {
            exe: &exe,
            version: manager_version,
            sha256: &sha,
        },
        files: &[
            "unvet-desktop.exe",
            "unvet-cli.exe",
            "NPClient.dll",
            "NPClient64.dll",
            "TrackIR.exe",
            "unvet-uninstall-compatible-layers.exe",
            "LICENSE",
            "README.md",
            "THIRD_PARTY_NOTICES.md",
        ],
    };
    let asset = pkg.build(&stage, &out)?;
    println!("{} {} {}", asset.tag, asset.path.display(), asset.sha256);
    Ok(())
}
