//! Version planning and offline UNPM packaging for xtasks and release examples.
pub mod versioning;
pub use semver::Version;
#[cfg(feature = "package")]
mod package;
#[cfg(feature = "package")]
pub use package::{Artifact, Manager, Package};
