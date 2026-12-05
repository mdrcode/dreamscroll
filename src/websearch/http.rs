//! The two rules every search wire shares: a `429` is an instruction, and any other non-success is a
//! fact about the provider.
//!
//! The distinction is the fetch layer's, not ours: a rate limit latches the provider and is never
//! cached as an answer, while a failed call may be cached briefly so a sick provider is not hammered.
//! An unreadable body is a failure too — reading it as "no results" would cache a negative for a
//! month.

use crate::fetch::FetchError;

/// The provider's `Retry-After`, in seconds, when it sent a usable one.
///
/// The header is optional and may hold an HTTP date rather than a delta. Either way there is no
/// number to wait: reporting one would assert the provider asked for a wait it never asked for.
pub(crate) fn retry_after_secs(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    headers
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// The response, or why it is unusable.
pub(crate) fn checked(
    response: reqwest::Response,
    what: &str,
) -> Result<reqwest::Response, FetchError> {
    let status = response.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err(FetchError::RateLimited {
            retry_after_secs: retry_after_secs(response.headers()),
        });
    }
    if !status.is_success() {
        return Err(FetchError::Failed(format!("{what} returned {status}")));
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a plain number is a wait we can honour. No header, or an HTTP date, is `None`.
    #[test]
    fn a_retry_after_is_read_only_when_it_is_a_number() {
        let mut headers = reqwest::header::HeaderMap::new();
        assert_eq!(retry_after_secs(&headers), None);

        headers.insert(reqwest::header::RETRY_AFTER, " 45 ".parse().expect("45"));
        assert_eq!(retry_after_secs(&headers), Some(45));

        headers.insert(
            reqwest::header::RETRY_AFTER,
            "Wed, 21 Oct 2015 07:28:00 GMT".parse().expect("a date"),
        );
        assert_eq!(retry_after_secs(&headers), None);
    }
}
