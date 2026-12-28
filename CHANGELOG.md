# Changelog

All notable changes to this project will be documented in this file.

The format is based on Keep a Changelog, and this project follows Semantic Versioning.

## [Unreleased]

### UNVET 2.2.0 (native Windows x64)

- [Japanese release notes and screenshots](docs/releases/2.2.0/README.md) and [migration and rollback](docs/migration-2.2.md).
- Block desktop and CLI startup during an incomplete UNPM transaction. Reopen standalone UNPM under the same Windows account to recover.
- Introduced the native cockpit, separate application settings, directional tuning and shortcut conflict suggestions.
- Save edits explicitly. Game output starts stopped on every launch. VMC forwarding is independent.
- The standalone UNPM 2.10.0 migrates verified 2.1.0 installations in place, backs up the original files including the obsolete DLL and keeps user settings. Bundled UNPM handles subsequent updates.
- Cancelling shutdown keeps edits. Check game DLLs before closing and verify the previous installation before restarting after an update failure.
- Switch between system language, Japanese and English without losing edits or the current center.
- Added an opt-in driving mode for ETS2 and ATS with gaze-assisted turns, mirror hold, adjustable release and a vertical dead zone.
- Added independent head and eye gains and inversions, a live view monitor, and a reversible driving preview for existing profiles.
- Added a click-through Windows centering guide with timed capture, review, apply and undo.
- Point the gold key only at the next step: check the input, center the view, allow output, or save. Selected options now use an amber outline instead of the same solid gold.
- Tell waiting apart from failure. "No packets yet" no longer stays on screen as an error after VMC/OSC or iFacialMocap tracking starts.
- Restart from the window to apply a saved input or output change. Save with Ctrl+S.
- Reduced the CPU use of the live monitor from a whole core to about a fifth of one, with an identical picture.
- Receive UNMF 2 from U.N. Motion without any setting: programs on the same PC talk over a named pipe, so no port is opened and Windows asks nothing. Senders of UNMF 1 still work.
- Follow only the person marked as the owner of the PC, and keep to one sender while two are sending.
- Tell U.N. Package Manager about unsaved settings, so that an update can ask to close the window and wait for the answer.
- Expire stale UNMF/Z head and eye samples independently. Distinguish missing signals, measured zero, and blocked output.

### Changed

- Breaking: VMC/OSC and UNMF/Z input pitch is no longer inverted during output mapping, aligning pitch direction with the sender's pose direction.

### Added

- Desktop GUI now uses a UN-series style app shell with topbar status, side-rail section navigation, and denser operational readouts aligned with the newer UN Avatar / UN Motion Supervisor Console structure.
- Desktop GUI live pose diagram with raw/mapped yaw-pitch vectors and compact input endpoint readout for faster tracking direction diagnosis.
- UNMF/Z input support: desktop and CLI runtimes can now subscribe to configurable UNMF/Z base keys and topic modes, then combine partial `UNMotionFrame` head/eye updates from filtered publishers as a tracking source.
- ETS2 / ATS Relative output backend now exposes a dedicated "Auto return speed" angular velocity setting that controls the speed at which the accumulated yaw/pitch are returned toward center when Auto return to center fires. The default is 60 deg/sec, slower than the regular Speed (120 deg/sec by default), avoiding the abrupt center-snap that could feel disorienting in v1.4.0.

### Fixed

- ETS2 / ATS Relative: the auto-return-to-center motion is no longer scaled to the full `Speed` value (which was much faster than the user's typical head-shake input speed). The auto-return now uses its own configurable angular velocity.

## [1.4.0] - 2026-05-03

### Changed

- Release current desktop and CLI build as v1.4.0.

## [1.1.0] - 2026-04-25

### Added

- VMC/OSC raw UDP passthrough feature (configurable targets, runtime controls, desktop GUI support).

### Changed

- VMC/OSC receive path now uses dedicated reader threading for smoother ingestion under load.
- Runtime output path avoids unnecessary backend apply work when output is not live.

## [1.0.0] - 2026-04-25

### Added

- Initial public OSS release baseline.
- Desktop runtime support for both iFacialMocap (UDP/TCP) and VMC/OSC input.
- Standalone CLI runtime binary: `unvet-cli`.
- Windows compatibility bootstrap for NPClient-compatible and TrackIR-compatible interop.
- Compatibility layer uninstall utility: `unvet-uninstall-compatible-layers.exe`.
- Clean-room compatibility policy documentation and guard script.
- Release packaging script to produce `unvet-<version>.zip` in `release-packages`.
- Basic CI workflows for Rust checks, frontend checks, and package builds.

### Changed

- Workspace crate entrypoint moved from the old `unvet-app` crate to `unvet-cli`.
- Default input source now targets VMC/OSC for initial runtime configuration.
- Packaging output defaults to repository-level `release-packages`.

### Removed

- Legacy `crates/app` entrypoint crate.
