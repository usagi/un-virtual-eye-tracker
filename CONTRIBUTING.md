# Contributing

Thank you for contributing to UNVET.

## Ground Rules

- Keep changes small and focused.
- Prefer one functional objective per commit.
- Follow clean-room rules for compatibility code. Read `docs/clean-room-compatibility.md`.
- Do not include proprietary SDK headers, leaked code, or unclear-license sources.

## Development Setup

### Prerequisites

- Rust stable toolchain
- Node.js 20+
- Windows is the primary target platform

### Install frontend dependencies

```powershell
cd apps/desktop
npm ci
```

## Required Local Checks

Run these before opening a pull request.

```powershell
cargo fmt --all -- --check
cargo test --workspace
cargo xtask check-clean-room
```

```powershell
cd apps/desktop
npm run check
```

Windows release package validation (Python 3.11+, after npm ci in apps/desktop).
Use a fresh notices path and review any missing texts. The output directory must exist.
For a package with the manager, see [vendor/UNPM.md](vendor/UNPM.md).

```powershell
cd ..\..
cargo install extrude-licenses --version '=2.2.0' --locked
cargo fetch --target x86_64-pc-windows-msvc
New-Item -ItemType Directory -Force target | Out-Null
python -X utf8 xtask/notices.py extrude-licenses target/product-notices.md
cargo xtask make-release-package --product-notices target/product-notices.md
```

## Pull Request Checklist

- Explain what changed and why.
- Link related issue(s) if available.
- Include test evidence (command output summary is enough).
- For compatibility-layer changes, include:
  - observation source,
  - assumptions made,
  - intentionally unimplemented items.

## Commit Guidance

The repository roadmap defines preferred commit granularity in `docs/roadmap.md`.

## Code Style

- Rust formatting is enforced with `cargo fmt`.
- Keep module boundaries clear: input, core mapping/filtering, output backends, UI/runtime.
- Add tests when behavior changes or bug fixes are introduced.
