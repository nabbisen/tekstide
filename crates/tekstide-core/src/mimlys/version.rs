//! The version of the mimlys Tekstide runs, from `mimlys --version`.
//!
//! **Supported: from 0.16.0, up to but not including 2.0.0** (*Settled* 5). 0.15 has no way to
//! answer a particular request (`--approval` is not a flag it has), and mimlys's contract is frozen
//! from 0.16 and unchanged through 1.x: a 2.0 may change it, and Tekstide reads it before trusting
//! it. `--version` answers even with a configuration that does not load (Q11), so it is the one
//! command that can say what this is before anything else is asked.

/// The first version Tekstide works with.
pub const OLDEST_SUPPORTED: Version = Version {
    major: 0,
    minor: 16,
    patch: 0,
};
/// The first version Tekstide does not work with.
pub const FIRST_UNSUPPORTED: Version = Version {
    major: 2,
    minor: 0,
    patch: 0,
};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    pub fn is_supported(self) -> bool {
        self >= OLDEST_SUPPORTED && self < FIRST_UNSUPPORTED
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// `mimlys X.Y.Z` and one line break, exactly: nothing before, nothing after, three numbers of
/// ASCII digits. Anything else is `None`, and the caller says the output was unreadable.
pub fn parse_version_output(output: &[u8]) -> Option<Version> {
    let text = std::str::from_utf8(output).ok()?;
    let line = text.strip_suffix('\n')?;
    let numbers = line.strip_prefix("mimlys ")?;
    let mut parts = numbers.split('.');
    let mut next = || -> Option<u64> {
        let part = parts.next()?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    let version = Version {
        major: next()?,
        minor: next()?,
        patch: next()?,
    };
    if parts.next().is_some() {
        return None;
    }
    Some(version)
}

#[cfg(test)]
mod tests;
