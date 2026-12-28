# UNPM integration for UNVET

The two MIT snapshots are taken from the matching directories in the UNPM
repository, both at 1.0.0 (freeze-1.0.0-recovery). Each SHA256SUMS
records the exact upstream bytes. Refresh Cargo.toml, README.md, LICENSE, src/ and the
unpm-build release example together, compare both checksum lists with upstream,
and review the pinned manager version and SHA-256 in apps/native/unpm.json. Keep both crates
outside the product workspace. Only un-packagemanager ships in the desktop
dependency graph. unpm-build belongs to xtask.

The Web About card probes the local package on mount. Only the manual action
launches the manager after checking its digest against the adjacent manifest.
This checks consistency, not the authenticity of an untrusted installation.

For a managed Windows x64 build, use a dedicated CARGO_TARGET_DIR and an empty
output directory. Supply the approved manager and the UTF-8 Markdown generated
by extrude-licenses 2.1.0 for the matching product and manager dependency sets.

    cargo install extrude-licenses --version '=2.1.0' --locked
    cargo fetch --target x86_64-pc-windows-msvc
    python -X utf8 UNPM/desktop/unvet_notices.py extrude-licenses . PATH
    cargo xtask make-release-package --output-dir OUT --unpm-manager EXE --unpm-notices PATH

Replace UNPM with the manager checkout path. Use a new output file for PATH.
Python 3.11+ and npm ci in apps/desktop are required. For a standalone
UNVET ZIP, follow CONTRIBUTING.md. See xtask/notice-sources/index.json for
version-specific license sources, package integrity and file hashes.

The command checks the hand-maintained UNUIT notice first, appends two LF bytes
and the generated document (without a leading BOM) to the staged copy, and
checks the archived bytes. Audit the generated inventory and missing license
texts separately before distribution. The packer does not run the generator,
publish, change versions or update an installation.

For comparison use --unpm-pack TOOL instead of --unpm-manager EXE with the
same notices and a fresh output directory. Legacy external packaging without
notices and the unmanaged ZIP command remain available for compatibility.
