//! Allowlisted operational fields for SDK tracing events.

/// Fields permitted in an SDK log event. Never put headers, URLs, bodies, or error messages here.
#[derive(Default)]
pub(crate) struct CallLog<'a> {
    pub method: Option<&'a str>,
    pub path: Option<&'a str>,
    pub bucket_id: Option<&'a str>,
    pub bucket_name: Option<&'a str>,
    pub file_id: Option<&'a str>,
    pub file_name: Option<&'a str>,
    pub status: Option<u16>,
    pub b2_code: Option<&'a str>,
    pub request_id: Option<&'a str>,
    pub attempt: Option<u32>,
    pub max_attempts: Option<u32>,
    pub backoff_ms: Option<u128>,
    pub duration_ms: Option<u128>,
    pub bytes: Option<usize>,
}

impl CallLog<'_> {
    pub fn debug(&self) {
        tracing::debug!(target: concat!(env!("CARGO_PKG_NAME"), "::http"),
            method = ?self.method, path = ?self.path,
            bucket_id = ?self.bucket_id, bucket_name = ?self.bucket_name,
            file_id = ?self.file_id, file_name = ?self.file_name,
            status = ?self.status, b2_code = ?self.b2_code,
            request_id = ?self.request_id, attempt = ?self.attempt,
            max_attempts = ?self.max_attempts, backoff_ms = ?self.backoff_ms,
            duration_ms = ?self.duration_ms, bytes = ?self.bytes,
            "request");
    }

    pub fn warn(&self) {
        tracing::warn!(target: concat!(env!("CARGO_PKG_NAME"), "::http"),
            method = ?self.method, path = ?self.path,
            bucket_id = ?self.bucket_id, bucket_name = ?self.bucket_name,
            file_id = ?self.file_id, file_name = ?self.file_name,
            status = ?self.status, b2_code = ?self.b2_code,
            request_id = ?self.request_id, attempt = ?self.attempt,
            max_attempts = ?self.max_attempts, backoff_ms = ?self.backoff_ms,
            duration_ms = ?self.duration_ms, bytes = ?self.bytes,
            "request failed or retrying");
    }
}

#[cfg(test)]
mod tests {
    use super::CallLog;

    #[test]
    fn allowlisted_fields_are_typed() {
        let fields = CallLog {
            method: Some("POST"),
            path: Some("b2_list_buckets"),
            bucket_id: Some("bucket-id"),
            bucket_name: Some("bucket"),
            file_id: Some("file-id"),
            file_name: Some("file"),
            status: Some(429),
            b2_code: Some("too_many_requests"),
            request_id: Some("request-id"),
            attempt: Some(1),
            max_attempts: Some(5),
            backoff_ms: Some(1000),
            duration_ms: Some(10),
            bytes: Some(2),
        };
        fields.debug();
        fields.warn();
    }
}
