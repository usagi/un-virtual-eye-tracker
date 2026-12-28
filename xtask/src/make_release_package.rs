use anyhow::{Context, Result, anyhow, bail};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

const COPY_BUFFER_SIZE: usize = 64 * 1024;

pub struct Options {
 pub repo_root: PathBuf,
 pub version: Option<String>,
 pub output_dir: Option<PathBuf>,
 pub skip_build: bool,
 pub keep_staging: bool,
 pub unpm_pack: Option<PathBuf>,
 pub unpm_manager: Option<PathBuf>,
 pub unpm_notices: Option<PathBuf>,
 pub product_notices: Option<PathBuf>,
}

const REQUIRED_RELEASE_FILES: &[&str] = &[
 "unvet-desktop.exe",
 "unvet-cli.exe",
 "unvet_desktop_lib.dll",
 "NPClient.dll",
 "NPClient64.dll",
 "TrackIR.exe",
 "unvet-uninstall-compatible-layers.exe",
];

const REQUIRED_ROOT_FILES: &[&str] = &["LICENSE", "README.md", "THIRD_PARTY_NOTICES.md"];

fn validate_notices(native: &str, web: &str, notices: &str) -> Result<()> {
 let native = native.replace("\r\n", "\n");
 let license = native.trim();
 if !license.starts_with("MIT License") || web.replace("\r\n", "\n").trim() != license {
  bail!("UNUIT licenses missing or inconsistent");
 }
 if !notices
  .replace("\r\n", "\n")
  .split_once("## U.N. UIT (UNUIT)")
  .is_some_and(|(_, body)| body.contains(license))
 {
  bail!("THIRD_PARTY_NOTICES.md must contain the complete UNUIT license");
 }
 Ok(())
}

#[test]
fn unuit_release_notices() {
 let native = include_str!("../../vendor/unuit/LICENSE");
 let web = include_str!("../../apps/desktop/src/vendor/unuit/LICENSE");
 let notices = include_str!("../../THIRD_PARTY_NOTICES.md");
 validate_notices(native, web, notices).unwrap();
 assert!(validate_notices(native, web, "").is_err());
 assert!(validate_notices(native, web, &notices.replace("Copyright", "Removed")).is_err());
 assert!(validate_notices(native, "", notices).is_err());
}

fn append_notices(manual: &mut String, generated: &str) -> Result<()> {
 let body = generated.strip_prefix('\u{feff}').unwrap_or(generated);
 let normalized = body.replace("\r\n", "\n");
 let license = include_str!("../../vendor/un-packagemanager/LICENSE").trim();
 if body.contains('\0') || !normalized.contains(license) || !normalized.contains("un-packagemanager") {
  bail!("expected extrude-licenses Markdown with the UNPM bridge and full MIT notice");
 }
 manual.push_str("\n\n");
 manual.push_str(body);
 Ok(())
}

#[test]
fn generated_notices_preserve_both_documents() {
 let mut doc = String::from("manual\r\n");
 assert!(append_notices(&mut doc, "\u{feff} \n").is_err());
 assert!(append_notices(&mut doc, "invalid\0").is_err());
 assert!(append_notices(&mut doc, "un-packagemanager").is_err());
 let license = include_str!("../../vendor/un-packagemanager/LICENSE");
 assert_eq!(license, include_str!("../../vendor/unpm-build/LICENSE"));
 let body = format!("## 許諾\r\nun-packagemanager  \n{license}");
 append_notices(&mut doc, &format!("\u{feff}{body}")).unwrap();
 assert_eq!(doc, format!("manual\r\n\n\n{body}"));
}

pub fn run(opts: Options) -> Result<()> {
 let repo_root = opts
  .repo_root
  .canonicalize()
  .with_context(|| format!("failed to resolve repository root: {}", opts.repo_root.display()))?;

 let version = match opts.version {
  Some(v) if !v.trim().is_empty() => v,
  _ => default_version(&repo_root)?,
 };

 if !version
  .bytes()
  .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
 {
  bail!("invalid version in package name");
 }
 let managed = opts.unpm_pack.is_some() || opts.unpm_manager.is_some();
 if !managed && opts.unpm_notices.is_some() {
  bail!("--unpm-notices requires --unpm-manager or --unpm-pack");
 }
 if managed && version != default_version(&repo_root)? {
  bail!("UNPM package version must match tauri.conf.json");
 }
 let package_name = format!("unvet-{}", version);
 let release_dir = std::env::var_os("CARGO_TARGET_DIR")
  .map(|dir| repo_root.join(dir))
  .unwrap_or_else(|| repo_root.join("target"))
  .join("release");
 let staging_root = release_dir.join("package");
 let staging_dir = staging_root.join(&package_name);

 let output_dir = match opts.output_dir {
  Some(p) => p,
  None => repo_root.join("release-packages"),
 };
 fs::create_dir_all(&output_dir).with_context(|| format!("failed to create output directory: {}", output_dir.display()))?;
 let output_dir = output_dir
  .canonicalize()
  .with_context(|| format!("failed to resolve output directory: {}", output_dir.display()))?;
 let suffix = if managed { "-windows-x86_64.zip" } else { ".zip" };
 let zip_path = output_dir.join(format!("{package_name}{suffix}"));

 let mut notices = fs::read_to_string(repo_root.join("THIRD_PARTY_NOTICES.md"))?;
 validate_notices(
  &fs::read_to_string(repo_root.join("vendor/unuit/LICENSE"))?,
  &fs::read_to_string(repo_root.join("apps/desktop/src/vendor/unuit/LICENSE"))?,
  &notices,
 )?;
 if let Some(path) = opts.unpm_notices.or(opts.product_notices) {
  let generated = fs::read_to_string(&path).with_context(|| format!("failed to read notices: {}", path.display()))?;
  append_notices(&mut notices, &generated)?;
 }

 if !opts.skip_build {
  run_cargo_build(&repo_root)?;
 }

 if staging_dir.exists() {
  fs::remove_dir_all(&staging_dir).with_context(|| format!("failed to clean staging dir: {}", staging_dir.display()))?;
 }
 fs::create_dir_all(&staging_dir).with_context(|| format!("failed to create staging dir: {}", staging_dir.display()))?;

 let mut missing: Vec<PathBuf> = Vec::new();
 for file_name in REQUIRED_RELEASE_FILES {
  let source = release_dir.join(file_name);
  if !source.exists() {
   missing.push(source);
   continue;
  }
  fs::copy(&source, staging_dir.join(file_name)).with_context(|| format!("failed to copy required artifact: {}", source.display()))?;
 }

 if !missing.is_empty() {
  let joined = missing.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n");
  bail!("required release artifacts are missing:\n{}", joined);
 }

 for file_name in REQUIRED_ROOT_FILES {
  let dest = staging_dir.join(file_name);
  if *file_name == "THIRD_PARTY_NOTICES.md" {
   fs::write(dest, &notices)?;
  } else {
   let source = repo_root.join(file_name);
   fs::copy(&source, dest).with_context(|| format!("failed to copy required document: {}", source.display()))?;
  }
 }

 if let Some(manager) = opts.unpm_manager {
  let pin: serde_json::Value = serde_json::from_slice(&fs::read(repo_root.join("apps/native/unpm.json"))?)?;
  let files = [REQUIRED_RELEASE_FILES, REQUIRED_ROOT_FILES].concat();
  let asset = unpm_build::Package {
   id: "unvet",
   repository: "usagi/un-virtual-eye-tracker",
   target: "x86_64-pc-windows-msvc",
   version: version.parse()?,
   manager: unpm_build::Manager {
    exe: &manager,
    version: pin["version"].as_str().context("missing UNPM version")?.parse()?,
    sha256: pin["sha256"].as_str().context("missing UNPM hash")?,
   },
   files: &files,
  }
  .build(&staging_dir, &output_dir)?;
  if asset.path != zip_path {
   bail!("unexpected UNPM archive path: {}", asset.path.display());
  }
  println!("PACKAGE_SHA256={}", asset.sha256);
 } else if let Some(tool) = opts.unpm_pack {
  let status = Command::new(tool)
   .arg(&staging_dir)
   .arg(&zip_path)
   .status()
   .context("failed to start unpm-pack")?;
  if !status.success() {
   bail!("unpm-pack failed: {status}");
  }
 } else {
  if zip_path.exists() {
   fs::remove_file(&zip_path).with_context(|| format!("failed to remove existing zip: {}", zip_path.display()))?;
  }
  create_zip(&staging_root, &package_name, &zip_path)?;
 }

 // Validate the final archive too, including output produced by an external packer.
 verify_archive(File::open(&zip_path)?, &package_name, notices.as_bytes())?;

 if !opts.keep_staging {
  fs::remove_dir_all(&staging_dir).with_context(|| format!("failed to remove staging dir: {}", staging_dir.display()))?;

  if staging_root.exists() && fs::read_dir(&staging_root)?.next().is_none() {
   fs::remove_dir(&staging_root).with_context(|| format!("failed to remove empty staging root: {}", staging_root.display()))?;
  }
 }

 let metadata = fs::metadata(&zip_path).with_context(|| format!("failed to stat zip: {}", zip_path.display()))?;
 println!("Release package created:");
 println!("- Path: {}", zip_path.display());
 println!("- Size: {} bytes", metadata.len());
 if let Ok(modified) = metadata.modified()
  && let Ok(since_epoch) = modified.duration_since(std::time::UNIX_EPOCH)
 {
  println!("- Updated: {} (epoch seconds)", since_epoch.as_secs());
 }
 println!("PACKAGE_PATH={}", zip_path.display());

 Ok(())
}

fn verify_archive(source: impl Read + std::io::Seek, package: &str, expected: &[u8]) -> Result<()> {
 let mut archive = zip::ZipArchive::new(source)?;
 let mut notices = archive.by_name(&format!("{package}/THIRD_PARTY_NOTICES.md"))?;
 let mut actual = Vec::new();
 notices.by_ref().take(expected.len() as u64 + 1).read_to_end(&mut actual)?;
 if actual != expected {
  bail!("packaged THIRD_PARTY_NOTICES.md differs from validated staging document");
 }
 Ok(())
}

#[test]
fn archive_notice_must_match() {
 use std::io::Cursor;
 let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
 zip.start_file("pkg/THIRD_PARTY_NOTICES.md", SimpleFileOptions::default()).unwrap();
 zip.write_all(b"full").unwrap();
 let bytes = zip.finish().unwrap().into_inner();
 verify_archive(Cursor::new(&bytes), "pkg", b"full").unwrap();
 assert!(verify_archive(Cursor::new(&bytes), "other", b"full").is_err());
 assert!(verify_archive(Cursor::new(&bytes), "pkg", b"ful").is_err());
}

fn default_version(repo_root: &Path) -> Result<String> {
 let tauri_config_path = repo_root.join("apps/desktop/src-tauri/tauri.conf.json");
 if !tauri_config_path.exists() {
  bail!("tauri config not found: {}", tauri_config_path.display());
 }
 let raw =
  fs::read_to_string(&tauri_config_path).with_context(|| format!("failed to read tauri config: {}", tauri_config_path.display()))?;
 let value: serde_json::Value =
  serde_json::from_str(&raw).with_context(|| format!("failed to parse tauri config: {}", tauri_config_path.display()))?;
 let version = value
  .get("version")
  .and_then(|v| v.as_str())
  .map(|s| s.trim())
  .filter(|s| !s.is_empty())
  .ok_or_else(|| anyhow!("version is missing in {}", tauri_config_path.display()))?;
 Ok(version.to_string())
}

fn run_cargo_build(repo_root: &Path) -> Result<()> {
 let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
 let status = Command::new(&cargo)
  .current_dir(repo_root)
  .args(["build", "--release", "-p", "unvet-desktop", "-p", "unvet-cli"])
  .status()
  .with_context(|| "failed to invoke cargo build")?;
 if !status.success() {
  bail!("cargo build failed with exit code {}", status.code().unwrap_or(-1));
 }
 Ok(())
}

fn create_zip(staging_root: &Path, package_name: &str, zip_path: &Path) -> Result<()> {
 let package_dir = staging_root.join(package_name);
 let file = File::create(zip_path).with_context(|| format!("failed to create zip: {}", zip_path.display()))?;
 let mut writer = zip::ZipWriter::new(BufWriter::new(file));
 let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

 for entry in WalkDir::new(&package_dir).into_iter().filter_map(|e| e.ok()) {
  let path = entry.path();
  // Compute zip-relative path including the top-level package directory, mirroring `Compress-Archive`.
  let rel = path
   .strip_prefix(staging_root)
   .with_context(|| format!("failed to compute relative path for {}", path.display()))?;
  // zip uses forward slashes regardless of platform.
  let name = rel
   .components()
   .map(|c| c.as_os_str().to_string_lossy().into_owned())
   .collect::<Vec<_>>()
   .join("/");

  if entry.file_type().is_dir() {
   if name.is_empty() {
    continue;
   }
   writer
    .add_directory(format!("{}/", name), options)
    .with_context(|| format!("failed to add directory entry: {}", name))?;
  } else if entry.file_type().is_file() {
   writer
    .start_file(&name, options)
    .with_context(|| format!("failed to start zip entry: {}", name))?;
   let mut reader = BufReader::new(File::open(path).with_context(|| format!("failed to open {}", path.display()))?);
   let mut buf = [0u8; COPY_BUFFER_SIZE];
   loop {
    let n = reader.read(&mut buf)?;
    if n == 0 {
     break;
    }
    writer.write_all(&buf[..n])?;
   }
  }
 }

 writer.finish().with_context(|| "failed to finalize zip archive")?;
 Ok(())
}
