//! `User-Agent` construction and caller-suffix validation.
//!
//! The SDK sends `b2-sdk/<version> (rust/<rustc>; <os>/<arch>)`. A caller may append a suffix;
//! invalid HTTP header bytes are rejected with [`crate::ErrorKind::InvalidConfig`].

use crate::error::Error;

/// The base `User-Agent`, without any caller suffix.
pub fn base() -> String {
    format!(
        "b2-sdk/{} (rust/{}; {}/{})",
        env!("CARGO_PKG_VERSION"),
        env!("B2_RUSTC_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}

/// Builds the full `User-Agent`, appending `suffix` after a space when present.
///
/// Returns [`crate::ErrorKind::InvalidConfig`] when `suffix` contains a control byte (CR/LF included) or any
/// other byte not valid in an HTTP header value.
pub fn build(suffix: Option<&str>) -> Result<String, Error> {
    let base = base();
    let Some(suffix) = suffix else {
        return Ok(base);
    };
    if suffix.is_empty() {
        return Ok(base);
    }
    // Reject control characters (CR/LF among them) and DEL; HeaderValue would also refuse these, but
    // doing it here yields a clear `InvalidConfig` instead of a transport-level failure.
    if suffix.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err(Error::invalid_config(
            "User-Agent suffix must not contain control characters",
        ));
    }
    if http::HeaderValue::from_str(&format!("{base} {suffix}")).is_err() {
        return Err(Error::invalid_config(
            "User-Agent suffix is not a valid HTTP header value",
        ));
    }
    Ok(format!("{base} {suffix}"))
}

#[cfg(test)]
#[path = "user_agent_tests.rs"]
mod tests;
