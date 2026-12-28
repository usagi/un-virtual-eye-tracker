//! App-side bridge. Never searches PATH, starts an update silently, or changes cwd.
#![forbid(unsafe_code)]
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Error, ErrorKind},
    path::{Path, PathBuf},
    process::Command,
};
const MANAGER: &str = if cfg!(windows) {
    "un-packagemanager.exe"
} else {
    "un-packagemanager"
};

/// Probe the package next to this executable. If requested, open its interactive
/// manager directly so it can identify its parent for update and restart.
/// Returns false for an unpackaged app. Invalid package data is an error.
pub fn bundled(product: &str, launch: bool) -> io::Result<bool> {
    let exe = std::env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or_else(|| invalid("missing application directory"))?;
    let Some(manager) = resolve(dir, product, launch)? else {
        return Ok(false);
    };
    if launch {
        let child = Command::new(manager).current_dir(dir).spawn()?;
        #[cfg(unix)]
        {
            let mut child = child;
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        #[cfg(not(unix))]
        drop(child);
    }
    Ok(true)
}
fn invalid(msg: &'static str) -> Error {
    Error::new(ErrorKind::InvalidData, msg)
}
fn resolve(dir: &Path, product: &str, verify: bool) -> io::Result<Option<PathBuf>> {
    let manager = dir.join(MANAGER);
    let meta = dir.join("un-package.json");
    for p in [&meta, &manager] {
        match p.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
            Ok(m) if !m.is_file() => return Err(invalid("expected regular UNPM package files")),
            _ => {}
        }
    }
    let data = fs::read(meta)?;
    let manifest: serde_json::Value = serde_json::from_slice(&data)?;
    if manifest["schema"] != 2 || product.is_empty() || manifest["id"] != product {
        return Err(invalid("unexpected UNPM product or schema"));
    }
    let sha = manifest["files"][MANAGER]
        .as_str()
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| invalid("missing manager digest"))?;
    if verify {
        let mut h = Sha256::new();
        io::copy(&mut fs::File::open(&manager)?, &mut h)?;
        if !sha.eq_ignore_ascii_case(&format!("{:x}", h.finalize())) {
            return Err(invalid("UNPM digest mismatch"));
        }
    }
    Ok(Some(manager))
}

#[test]
fn local_only() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    assert!(resolve(dir, "unvet", false)?.is_none());
    let exe = dir.join(MANAGER);
    fs::write(&exe, b"test")?;
    assert!(resolve(dir, "unvet", true)?.is_none());
    let meta = dir.join("un-package.json");
    fs::write(&meta,serde_json::json!({"schema":2,"id":"unvet","files":{(MANAGER):format!("{:x}",Sha256::digest(b"test"))}}).to_string())?;
    assert!(resolve(dir, "another", true).is_err());
    assert_eq!(resolve(dir, "unvet", true)?, Some(exe.clone()));
    fs::write(exe, b"changed")?;
    assert!(resolve(dir, "unvet", true).is_err());
    fs::write(meta, "{}")?;
    assert!(resolve(dir, "unvet", false).is_err());
    Ok(())
}
