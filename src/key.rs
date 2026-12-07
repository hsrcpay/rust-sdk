//! API key inspection: which kind of key a string is, and which mode it selects.

use crate::error::Error;

/// The API recognises a key by `sk_` or `pk_` appearing within its first 32 characters.
const PREFIX_WINDOW: usize = 32;

/// The two kinds of HSRCPay API key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum KeyKind {
    /// `sk_live_...` or `sk_test_...`: server side, the full account API.
    Secret,
    /// `pk_live_...` or `pk_test_...`: browsers and mobile apps, hosted checkout only.
    Publishable,
}

impl KeyKind {
    /// Detects the kind of an API key, or `None` when the value is not an HSRCPay API key.
    ///
    /// ```
    /// use hsrcpay::KeyKind;
    ///
    /// assert_eq!(KeyKind::detect("sk_test_abc"), Some(KeyKind::Secret));
    /// assert_eq!(KeyKind::detect("pk_live_abc"), Some(KeyKind::Publishable));
    /// assert_eq!(KeyKind::detect("not-a-key"), None);
    /// ```
    pub fn detect(api_key: &str) -> Option<KeyKind> {
        let head: String = api_key.chars().take(PREFIX_WINDOW).collect();
        if head.contains("sk_") {
            Some(KeyKind::Secret)
        } else if head.contains("pk_") {
            Some(KeyKind::Publishable)
        } else {
            None
        }
    }
}

/// Whether a key selects the sandbox. Sandbox keys carry `_test_`; there is no separate host or option.
///
/// ```
/// assert!(hsrcpay::is_test_key("sk_test_abc"));
/// assert!(!hsrcpay::is_test_key("sk_live_abc"));
/// ```
pub fn is_test_key(api_key: &str) -> bool {
    api_key.contains("_test_")
}

/// Trims the key and checks that it is the kind of key the client needs.
pub(crate) fn validate(api_key: &str, expected: KeyKind, client: &str) -> Result<String, Error> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err(Error::validation("api_key is required"));
    }
    // The key travels in a header, so it must be printable ASCII without spaces.
    if !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::validation("api_key contains characters that are not allowed in an API key"));
    }

    match (expected, KeyKind::detect(key)) {
        (KeyKind::Secret, Some(KeyKind::Secret)) | (KeyKind::Publishable, Some(KeyKind::Publishable)) => {
            Ok(key.to_owned())
        }
        (KeyKind::Secret, Some(KeyKind::Publishable)) => {
            Err(Error::validation(format!("{client} needs a secret key (sk_...). This is a publishable key.")))
        }
        (KeyKind::Secret, None) => {
            Err(Error::validation(format!("{client} needs a secret API key (sk_live_... or sk_test_...)")))
        }
        (KeyKind::Publishable, Some(KeyKind::Secret)) => Err(Error::validation(format!(
            "{client} needs a publishable key (pk_...). Never use a secret key (sk_...) in client-side code."
        ))),
        (KeyKind::Publishable, None) => {
            Err(Error::validation(format!("{client} needs a publishable API key (pk_live_... or pk_test_...)")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_the_kind_within_the_prefix_window() {
        assert_eq!(KeyKind::detect("sk_live_1"), Some(KeyKind::Secret));
        assert_eq!(KeyKind::detect("hsrc_sk_test_1"), Some(KeyKind::Secret));
        assert_eq!(KeyKind::detect("pk_test_1"), Some(KeyKind::Publishable));
        assert_eq!(KeyKind::detect("eyJhbGciOiJIUzI1NiJ9.jwt"), None);
        // A marker past the first 32 characters does not count.
        let late = format!("{}sk_live_1", "x".repeat(32));
        assert_eq!(KeyKind::detect(&late), None);
    }

    #[test]
    fn test_keys_select_the_sandbox() {
        assert!(is_test_key("sk_test_1"));
        assert!(is_test_key("pk_test_1"));
        assert!(!is_test_key("sk_live_1"));
    }

    #[test]
    fn validate_accepts_the_expected_kind_and_trims() {
        assert_eq!(validate("  sk_test_1\n", KeyKind::Secret, "Client").unwrap(), "sk_test_1");
        assert_eq!(validate("pk_test_1", KeyKind::Publishable, "PublicClient").unwrap(), "pk_test_1");
    }

    #[test]
    fn validate_rejects_the_wrong_kind() {
        for (key, expected) in [
            ("", KeyKind::Secret),
            ("   ", KeyKind::Secret),
            ("pk_test_1", KeyKind::Secret),
            ("some-jwt", KeyKind::Secret),
            ("sk_test_1", KeyKind::Publishable),
            ("some-jwt", KeyKind::Publishable),
            ("sk_test_with space", KeyKind::Secret),
            ("sk_test_ünicode", KeyKind::Secret),
        ] {
            let error = validate(key, expected, "Client").unwrap_err();
            assert_eq!(error.kind(), crate::ErrorKind::Validation, "{key:?}");
        }
    }

    #[test]
    fn validation_messages_never_echo_the_key() {
        let error = validate("pk_live_supersecretvalue", KeyKind::Secret, "Client").unwrap_err();
        assert!(!error.to_string().contains("supersecretvalue"));
    }
}
