//! Version comparison for the GitHub release feed.

/// Numeric, segment-wise `is `candidate` newer than `current`?
///
/// `latest.yml` publishes `2.0.0-beta.1`-style tags; only the dotted numbers
/// matter, and any pre-release suffix makes a build *older* than the same
/// numbers without one.
pub fn version_is_newer(candidate: &str, current: &str) -> bool {
    fn parse(text: &str) -> (Vec<u64>, bool) {
        let core = text.trim().trim_start_matches('v');
        let (numbers, suffix) = match core.find(['-', '+']) {
            Some(at) => (&core[..at], &core[at..]),
            None => (core, ""),
        };
        let parts = numbers
            .split('.')
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect();
        (parts, !suffix.is_empty())
    }

    let (mut left, left_pre) = parse(candidate);
    let (mut right, right_pre) = parse(current);
    let width = left.len().max(right.len());
    left.resize(width, 0);
    right.resize(width, 0);
    match left.cmp(&right) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => right_pre && !left_pre,
    }
}

#[cfg(test)]
mod tests {
    use super::version_is_newer;

    #[test]
    fn versions_compare_numerically() {
        assert!(version_is_newer("0.1.10", "0.1.9"));
        assert!(version_is_newer("0.2.0", "0.1.13"));
        assert!(!version_is_newer("0.1.9", "0.1.10"));
        assert!(!version_is_newer("1.0.0", "1.0.0"));
        assert!(version_is_newer("v1.2.0", "1.1.9"));
    }

    #[test]
    fn pre_releases_are_older_than_the_release() {
        assert!(!version_is_newer("2.0.0-beta.1", "2.0.0"));
        assert!(version_is_newer("2.0.0", "2.0.0-beta.1"));
    }
}
