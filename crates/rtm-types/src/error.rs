//! Failures that cross the process boundary.
//!
//! The logic layer must never hand the UI a finished English sentence: the
//! user's language is chosen in the UI, and the same operation can be started
//! from a menu, a settings toggle or a retry. So an operation fails with the
//! *source key* its call site would have used plus the arguments to fill in,
//! and the UI translates it on arrival with `i18n::tr_failure`.

use serde::{Deserialize, Serialize};

/// A translatable failure: `key` is an English source string from
/// `locales/en.json` (or a technical message that has no entry, which the UI
/// then shows verbatim), `args` fill its `{}` placeholders in order.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Failure {
    pub key: String,
    pub args: Vec<String>,
}

impl Failure {
    /// A failure whose text is already final (an OS error message, a path).
    pub fn plain(message: impl Into<String>) -> Self {
        Self {
            key: message.into(),
            args: Vec::new(),
        }
    }

    /// A translatable failure with no placeholders.
    pub fn key(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            args: Vec::new(),
        }
    }

    pub fn with_args<I, S>(key: impl Into<String>, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            key: key.into(),
            args: args.into_iter().map(Into::into).collect(),
        }
    }

    /// The English rendering, for logs and for the agent's own test output.
    /// The UI must use `i18n::tr_failure` instead.
    pub fn english(&self) -> String {
        let mut out = String::with_capacity(self.key.len() + 24);
        let mut rest = self.key.as_str();
        let mut used = 0;
        while let Some(at) = rest.find("{}") {
            out.push_str(&rest[..at]);
            if let Some(arg) = self.args.get(used) {
                out.push_str(arg);
            }
            used += 1;
            rest = &rest[at + 2..];
        }
        out.push_str(rest);
        out
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.english())
    }
}

impl std::error::Error for Failure {}

impl From<Failure> for String {
    fn from(failure: Failure) -> String {
        failure.english()
    }
}

pub type Result<T> = std::result::Result<T, Failure>;

/// `failure!("Failed to open the service: {}", error)` — the argument list is
/// formatted lazily, so no call site has to build intermediate strings.
/// `failure!("{name} failed: {error}")` is not supported: placeholders are
/// positional, so write `failure!("{} failed: {}", name, error)`.
#[macro_export]
macro_rules! failure {
    ($key:literal) => {
        $crate::Failure::key($key)
    };
    ($key:literal, [$($arg:expr),* $(,)?]) => {
        $crate::Failure::with_args($key, [$(format!("{}", $arg)),*])
    };
    ($key:literal, $first:expr, $($rest:expr),+ $(,)?) => {
        $crate::Failure::with_args(
            $key,
            [format!("{}", $first), $(format!("{}", $rest)),+],
        )
    };
    ($key:literal, $arg:expr) => {
        $crate::Failure::with_args($key, [format!("{}", $arg)])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_fill_in_order() {
        let failure = Failure::with_args("Failed to open the service: {}", ["access denied"]);
        assert_eq!(failure.english(), "Failed to open the service: access denied");
        assert_eq!(Failure::key("Cannot open the browser").english(), "Cannot open the browser");
    }

    #[test]
    fn plain_failures_are_shown_verbatim() {
        let failure = Failure::plain(r"C:\missing\path.exe");
        assert_eq!(failure.english(), r"C:\missing\path.exe");
        assert!(failure.args.is_empty());
    }
}
