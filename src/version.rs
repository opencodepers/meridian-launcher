use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A release version. Accepts tags with or without a leading `v`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(pub semver::Version);

impl Version {
    /// Parse a tag such as `v0.2.0`, `0.2.0` or `V1.4.0-rc.1`.
    pub fn parse_loose(input: &str) -> Result<Self, String> {
        let trimmed = input.trim();
        let without_v = trimmed
            .strip_prefix('v')
            .or_else(|| trimmed.strip_prefix('V'))
            .unwrap_or(trimmed);
        semver::Version::parse(without_v)
            .map(Version)
            .map_err(|_| format!("'{input}' is not a version"))
    }

    /// Version used in a release tag: `v0.2.0`.
    pub fn tag(&self) -> String {
        format!("v{}", self.0)
    }

    /// Version without the leading `v`: `0.2.0`.
    pub fn plain(&self) -> String {
        self.0.to_string()
    }

    pub fn major_minor_patch(&self) -> (u64, u64, u64) {
        (self.0.major, self.0.minor, self.0.patch)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "v{}", self.0)
    }
}

impl Serialize for Version {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.plain())
    }
}

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Version::parse_loose(&raw).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::Version;
    use std::cmp::Ordering;

    fn v(text: &str) -> Version {
        Version::parse_loose(text).unwrap()
    }

    #[test]
    fn newer_older_equal_with_and_without_v() {
        assert_eq!(v("v0.3.0").cmp(&v("0.2.0")), Ordering::Greater);
        assert_eq!(v("0.2.0").cmp(&v("v0.2.0")), Ordering::Equal);
        assert_eq!(v("v0.2.0").cmp(&v("v0.3.0")), Ordering::Less);
        assert_eq!(v("1.0.0").cmp(&v("v1.0.0")), Ordering::Equal);
        assert_eq!(v("V1.0.0").cmp(&v("v1.0.0")), Ordering::Equal);
        assert_eq!(v("v0.21.0").cmp(&v("0.3.0")), Ordering::Greater);
    }

    #[test]
    fn pre_release_is_older_than_release() {
        assert_eq!(v("v1.0.0-rc.1").cmp(&v("1.0.0")), Ordering::Less);
        assert_eq!(v("1.0.0-rc.2").cmp(&v("v1.0.0-rc.1")), Ordering::Greater);
        assert_eq!(v("1.0.0-rc.1").cmp(&v("v1.0.0-rc.1")), Ordering::Equal);
    }

    #[test]
    fn plain_and_tag_forms() {
        assert_eq!(v("v0.2.0").plain(), "0.2.0");
        assert_eq!(v("0.2.0").tag(), "v0.2.0");
        assert_eq!(v(" v0.2.0 ").plain(), "0.2.0");
        assert!(Version::parse_loose("release-2026").is_err());
        assert!(Version::parse_loose("").is_err());
    }
}
