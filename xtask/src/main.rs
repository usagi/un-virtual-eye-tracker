use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

mod bump_version;
mod check_clean_room;
mod make_release_package;

/// Repository helper tasks (replacement for the previous `tools/*.ps1` scripts).
#[derive(Debug, Parser)]
#[command(name = "xtask", about = "UNVET repository task runner", version)]
struct Cli {
 #[command(subcommand)]
 command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
 /// Bump repository package versions in manifests and lockfiles.
 BumpVersion {
  /// New SemVer version (for example, 1.4.1).
  version: String,
  /// Repository root (defaults to the workspace root).
  #[arg(long, value_name = "PATH")]
  repo_root: Option<PathBuf>,
  /// Show the files that would be updated without writing changes.
  #[arg(long)]
  dry_run: bool,
  /// Create git tag v<VERSION> and push tags after verifying no version files need updates.
  #[arg(long)]
  tag: bool,
 },
 /// Scan tracked source directories for clean-room policy violations.
 CheckCleanRoom {
  /// Repository root (defaults to the workspace root).
  #[arg(long, value_name = "PATH")]
  repo_root: Option<PathBuf>,
 },
 /// Assemble a native stage using the pinned UNPM release toolchain.
 PackNative {
  #[arg(long)]
  stage: PathBuf,
  #[arg(long)]
  manager: PathBuf,
  #[arg(long)]
  output_dir: PathBuf,
  #[arg(long)]
  version: String,
 },
 /// Build the portable release package (Windows zip).
 MakeReleasePackage {
  /// Repository root (defaults to the workspace root).
  #[arg(long, value_name = "PATH")]
  repo_root: Option<PathBuf>,
  /// Override the version embedded in the package name.
  #[arg(long, value_name = "VERSION")]
  version: Option<String>,
  /// Directory in which the resulting zip is written.
  #[arg(long, value_name = "PATH")]
  output_dir: Option<PathBuf>,
  /// Skip `cargo build --release` and reuse existing artifacts.
  #[arg(long)]
  skip_build: bool,
  /// Keep the staging directory after the zip is produced.
  #[arg(long)]
  keep_staging: bool,
  /// Optional UNPM packaging tool, next to un-packagemanager.exe.
  #[arg(long, value_name = "EXE")]
  unpm_pack: Option<PathBuf>,
  /// Package directly using the pinned manager and unpm-build.
  #[arg(long, value_name = "EXE", conflicts_with = "unpm_pack", requires = "unpm_notices")]
  unpm_manager: Option<PathBuf>,
  /// Append extrude-licenses UTF-8 Markdown to the staged notices only.
  #[arg(long, value_name = "PATH")]
  unpm_notices: Option<PathBuf>,
  /// Append the standalone product's generated notices to the ordinary ZIP.
  #[arg(long, value_name = "PATH", conflicts_with_all = ["unpm_manager", "unpm_pack", "unpm_notices"])]
  product_notices: Option<PathBuf>,
 },
}

fn workspace_root() -> PathBuf {
 // CARGO_MANIFEST_DIR points at the xtask crate; its parent is the workspace root.
 PathBuf::from(env!("CARGO_MANIFEST_DIR"))
  .parent()
  .map(PathBuf::from)
  .expect("xtask crate must live inside the workspace")
}

fn main() -> Result<()> {
 let cli = Cli::parse();
 match cli.command {
  Command::BumpVersion {
   version,
   repo_root,
   dry_run,
   tag,
  } => {
   let root = repo_root.unwrap_or_else(workspace_root);
   bump_version::run(bump_version::Options {
    repo_root: root,
    version,
    dry_run,
    tag,
   })
  },
  Command::CheckCleanRoom { repo_root } => {
   let root = repo_root.unwrap_or_else(workspace_root);
   check_clean_room::run(&root)
  },
  Command::PackNative {
   stage,
   manager,
   output_dir,
   version,
  } => {
   let pin: serde_json::Value = serde_json::from_slice(&std::fs::read(workspace_root().join("apps/native/unpm.json"))?)?;
   let asset = unpm_build::Package {
    id: "unvet",
    repository: "usagi/un-virtual-eye-tracker",
    target: "x86_64-pc-windows-msvc",
    version: version.parse()?,
    manager: unpm_build::Manager {
     exe: &manager,
     version: pin["version"]
      .as_str()
      .ok_or_else(|| anyhow::anyhow!("missing UNPM version"))?
      .parse()?,
     sha256: pin["sha256"].as_str().ok_or_else(|| anyhow::anyhow!("missing UNPM hash"))?,
    },
    files: &[
     "unvet.exe",
     "unvet-cli.exe",
     "NPClient.dll",
     "NPClient64.dll",
     "TrackIR.exe",
     "unvet-uninstall-compatible-layers.exe",
     "LICENSE",
     "THIRD_PARTY_NOTICES.md",
     "README.md",
    ],
   }
   .build(&stage, &output_dir)?;
   println!("{} {}", asset.path.display(), asset.sha256);
   Ok(())
  },
  Command::MakeReleasePackage {
   repo_root,
   version,
   output_dir,
   skip_build,
   keep_staging,
   unpm_pack,
   unpm_manager,
   unpm_notices,
   product_notices,
  } => {
   let root = repo_root.unwrap_or_else(workspace_root);
   make_release_package::run(make_release_package::Options {
    repo_root: root,
    version,
    output_dir,
    skip_build,
    keep_staging,
    unpm_pack,
    unpm_manager,
    unpm_notices,
    product_notices,
   })
  },
 }
}
