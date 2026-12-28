use crate::{Version, versioning::canonical};
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};
const META: &str = "un-package.json";
const LIMIT: u64 = 128 * 1024 * 1024;
/// Pin the exact binary shipped for this target.
pub struct Manager<'a> {
    pub exe: &'a Path,
    pub version: Version,
    pub sha256: &'a str,
}
/// Schema 2 uses a flat, explicit file list. Stage contains only the product files.
pub struct Package<'a> {
    pub id: &'a str,
    pub repository: &'a str,
    pub version: Version,
    pub target: &'a str,
    pub files: &'a [&'a str],
    pub manager: Manager<'a>,
}
#[derive(Debug)]
pub struct Artifact {
    pub path: PathBuf,
    pub sha256: String,
    pub tag: String,
    pub prerelease: bool,
}
fn hash(mut reader: impl Read) -> Result<String> {
    let mut h = Sha256::new();
    io::copy(&mut reader, &mut h)?;
    Ok(hex::encode(h.finalize()))
}
fn valid(s: &str) -> bool {
    !s.is_empty()
        && !s.ends_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}
impl Package<'_> {
    /// Build and verify a ZIP without network access, publishing, or overwriting files.
    pub fn build(&self, stage: &Path, out: &Path) -> Result<Artifact> {
        ensure!(canonical(&self.version), "noncanonical release version");
        self.write_archive(stage, out)
    }
    /// For isolated test feeds using legacy rc.N.test.N identifiers.
    pub fn rehearsal(&self, stage: &Path, out: &Path) -> Result<Artifact> {
        ensure!(
            self.version
                .pre
                .split_once(".test.")
                .is_some_and(|(head, n)| head.starts_with("rc.") && n.parse::<u64>().is_ok()),
            "expected local rc.N.test.N"
        );
        self.write_archive(stage, out)
    }
    fn write_archive(&self, stage: &Path, out: &Path) -> Result<Artifact> {
        let (suffix, manager) = match self.target {
            "x86_64-pc-windows-msvc" => ("windows-x86_64", "un-packagemanager.exe"),
            _ => anyhow::bail!("unsupported schema 2 target"),
        };
        ensure!(
            self.id.starts_with(|c: char| c.is_ascii_lowercase())
                && self
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
            "invalid id"
        );
        ensure!(
            self.repository
                .split_once('/')
                .is_some_and(|(owner, name)| valid(owner) && valid(name)),
            "expected owner/repo"
        );
        ensure!(
            self.version.build.is_empty() && canonical(&self.manager.version),
            "invalid version"
        );
        ensure!(
            stage.symlink_metadata()?.is_dir() && out.is_dir() && !self.files.is_empty(),
            "invalid staging or output"
        );
        ensure!(
            fs::read_dir(stage)?.count() == self.files.len(),
            "unexpected staging contents"
        );
        let base = format!("{}-{}", self.id, self.version);
        let path = out.join(format!("{base}-{suffix}.zip"));
        ensure!(!path.try_exists()?, "output already exists");
        let mut names = BTreeSet::from([META.to_owned(), manager.to_owned()]);
        let mut entries = Vec::new();
        for &name in self.files {
            ensure!(
                valid(name) && names.insert(name.to_ascii_lowercase()),
                "invalid or duplicate file {name}"
            );
            entries.push((name, stage.join(name)));
        }
        entries.push((manager, self.manager.exe.to_path_buf()));
        let mut files = BTreeMap::new();
        let mut size = 0;
        for (name, p) in &entries {
            let info = p.symlink_metadata()?;
            ensure!(
                info.is_file() && info.len() <= LIMIT - size,
                "invalid or oversized file {name}"
            );
            size += info.len();
            files.insert(*name, hash(File::open(p)?)?);
        }
        ensure!(
            files[manager].eq_ignore_ascii_case(self.manager.sha256),
            "UNPM digest mismatch"
        );
        #[derive(serde::Serialize)]
        struct Manifest<'a> {
            schema: u8,
            id: &'a str,
            repository: &'a str,
            target: &'a str,
            version: &'a Version,
            manager: &'a Version,
            files: &'a BTreeMap<&'a str, String>,
        }
        let meta = serde_json::to_vec_pretty(&Manifest {
            schema: 2,
            id: self.id,
            repository: self.repository,
            target: self.target,
            version: &self.version,
            manager: &self.manager.version,
            files: &files,
        })?;
        ensure!(
            meta.len() < 65536 && size + meta.len() as u64 <= LIMIT,
            "package exceeds size limit"
        );
        let mut tmp = tempfile::NamedTempFile::new_in(out)?;
        let mut zip = ZipWriter::new(tmp.as_file_mut());
        let opts = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(6))
            .last_modified_time(zip::DateTime::default());
        for (name, p) in entries {
            zip.start_file(format!("{base}/{name}"), opts)?;
            io::copy(&mut File::open(p)?.take(LIMIT + 1), &mut zip)?;
        }
        zip.start_file(format!("{base}/{META}"), opts)?;
        zip.write_all(&meta)?;
        zip.finish()?.sync_all()?;
        ensure!(
            tmp.as_file().metadata()?.len() <= LIMIT,
            "ZIP exceeds size limit"
        );
        let mut check = ZipArchive::new(tmp.reopen()?)?;
        paths_check(&mut check, &base, &files, &meta)?;
        drop(check);
        let sha256 = hash(tmp.reopen()?)?;
        tmp.persist_noclobber(&path)?;
        Ok(Artifact {
            path,
            sha256,
            tag: format!("v{}", self.version),
            prerelease: !self.version.pre.is_empty(),
        })
    }
}
fn paths_check(
    zip: &mut ZipArchive<File>,
    base: &str,
    files: &BTreeMap<&str, String>,
    meta: &[u8],
) -> Result<()> {
    ensure!(zip.len() == files.len() + 1, "invalid ZIP");
    for (name, expected) in files {
        ensure!(
            &hash(zip.by_name(&format!("{base}/{name}"))?)? == expected,
            "file changed: {name}"
        );
    }
    ensure!(
        hash(zip.by_name(&format!("{base}/{META}"))?)? == hash(meta)?,
        "invalid manifest"
    );
    Ok(())
}

#[test]
fn packaging_contract() -> Result<()> {
    let root = tempfile::tempdir()?;
    let stage = root.path().join("stage");
    let exe = root.path().join("manager");
    fs::create_dir(&stage)?;
    fs::write(&exe, b"manager")?;
    fs::write(stage.join("demo.exe"), b"demo")?;
    let sha = hash(File::open(&exe)?)?;
    let mut pkg = Package {
        id: "demo",
        repository: "owner/demo",
        version: "1.0.0-alpha.1".parse()?,
        target: "x86_64-pc-windows-msvc",
        files: &["demo.exe"],
        manager: Manager {
            exe: &exe,
            version: "1.0.0".parse()?,
            sha256: "wrong",
        },
    };
    assert!(pkg.build(&stage, root.path()).is_err());
    pkg.manager.sha256 = &sha;
    fs::write(stage.join("settings"), b"user")?;
    assert!(pkg.build(&stage, root.path()).is_err());
    fs::remove_file(stage.join("settings"))?;
    let a = pkg.build(&stage, root.path())?;
    assert!(a.prerelease);
    assert_eq!(a.tag, "v1.0.0-alpha.1");
    assert!(pkg.build(&stage, root.path()).is_err());
    let other = tempfile::tempdir()?;
    assert_eq!(pkg.build(&stage, other.path())?.sha256, a.sha256);
    pkg.version = "1.0.0-alpha1".parse()?;
    assert!(pkg.build(&stage, other.path()).is_err());
    Ok(())
}
