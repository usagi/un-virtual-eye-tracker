//! UN release policy v1. No clock, git state or API ordering in the decision.
use semver::Version;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    #[default]
    Stable,
    Preview,
    Manual,
}

const STAGES: [&str; 4] = ["experimental", "alpha", "beta", "rc"];
pub fn stage(v: &Version) -> Option<(&str, u64)> {
    let (name, n) = v.pre.split_once('.')?;
    if !STAGES.contains(&name) || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((name, n.parse().ok().filter(|i: &u64| *i > 0)?))
}

pub fn canonical(v: &Version) -> bool {
    v.build.is_empty() && (v.pre.is_empty() || stage(v).is_some())
}

impl Channel {
    pub fn accepts(self, v: &Version, marked: bool) -> bool {
        if self == Self::Manual || !canonical(v) {
            return false;
        }
        if v.pre.is_empty() {
            return !marked;
        }
        self == Self::Preview && matches!(stage(v), Some(("alpha" | "beta" | "rc", _)))
    }
}

/// History includes reserved versions, even if the corresponding asset was withdrawn.
pub fn next(history: &[Version], bump: &str, requested: &str) -> Result<Version, &'static str> {
    let old = history
        .iter()
        .filter(|v| v.pre.is_empty() && v.build.is_empty())
        .max()
        .ok_or("a stable baseline is required")?;
    let inc = |x: u64| x.checked_add(1).ok_or("version overflow");
    let base = match bump {
        "major" => Version::new(inc(old.major)?, 0, 0),
        "minor" => Version::new(old.major, inc(old.minor)?, 0),
        "patch" => Version::new(old.major, old.minor, inc(old.patch)?),
        _ => return Err("expected major, minor or patch"),
    };
    let rank = |s: &str| {
        STAGES
            .iter()
            .position(|name| *name == s)
            .ok_or("unknown release stage")
    };
    let target = if requested == "stable" {
        STAGES.len()
    } else {
        rank(requested)?
    };
    let mut n = 0;
    for v in history
        .iter()
        .filter(|v| (v.major, v.minor, v.patch) == (base.major, base.minor, base.patch))
    {
        if !canonical(v) {
            return Err("noncanonical version on target line");
        }
        let (s, k) = stage(v).ok_or("already released")?;
        if rank(s)? > target {
            return Err("stage regression");
        }
        if s == requested {
            n = n.max(k)
        }
    }
    if requested == "stable" {
        return Ok(base);
    }
    format!("{base}-{requested}.{}", inc(n)?)
        .parse()
        .map_err(|_| "invalid result")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(s: &str) -> Version {
        s.parse().unwrap()
    }
    #[test]
    fn progression() {
        let mut h = vec![v("2.1.0")];
        for (s, want) in [
            ("alpha", "2.2.0-alpha.1"),
            ("alpha", "2.2.0-alpha.2"),
            ("beta", "2.2.0-beta.1"),
            ("rc", "2.2.0-rc.1"),
            ("stable", "2.2.0"),
        ] {
            let result = next(&h, "minor", s).unwrap();
            assert_eq!(result, v(want));
            h.reverse();
            assert_eq!(next(&h, "minor", s), Ok(result.clone()));
            h.push(result);
        }
        assert_eq!(next(&h, "patch", "stable"), Ok(v("2.2.1")));
        assert_eq!(next(&h, "major", "alpha"), Ok(v("3.0.0-alpha.1")));
        let h = [v("2.2.0-beta.9"), v("2.1.0")];
        assert_eq!(next(&h, "minor", "beta"), Ok(v("2.2.0-beta.10")));
        assert!(next(&h, "minor", "alpha").is_err());
        assert!(next(&[v("2.1.0"), v("2.2.0-alpha1")], "minor", "alpha").is_err());
    }
    #[test]
    fn channels() {
        for (s, flag, stable, preview) in [
            ("2.2.0", false, true, true),
            ("2.2.0", true, false, false),
            ("2.2.0-alpha.1", false, false, true),
            ("2.2.0-beta.2", true, false, true),
            ("2.2.0-rc.3", true, false, true),
            ("2.2.0-experimental.1", true, false, false),
            ("2.2.0-alpha1", true, false, false),
            ("2.2.0-beta.0", true, false, false),
            ("2.2.0-rc.1.test.2", true, false, false),
            ("2.2.0+local", false, false, false),
        ] {
            assert_eq!(Channel::Stable.accepts(&v(s), flag), stable);
            assert_eq!(Channel::Preview.accepts(&v(s), flag), preview);
            assert!(!Channel::Manual.accepts(&v(s), flag));
        }
    }
}
