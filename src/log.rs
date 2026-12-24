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
    use std::{
        collections::HashMap,
        sync::{Arc, Mutex},
    };
    use tracing::{
        Event, Subscriber,
        field::{Field, Visit},
    };
    use tracing_subscriber::{Layer, layer::Context, prelude::*};

    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<HashMap<String, String>>>>);

    #[derive(Default)]
    struct Fields(HashMap<String, String>);

    impl Visit for Fields {
        fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
            self.0.insert(field.name().to_owned(), format!("{value:?}"));
        }
    }

    impl<S: Subscriber> Layer<S> for Capture {
        fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
            if event.metadata().level() == &tracing::Level::DEBUG
                && event.metadata().target() == "backblaze::http"
            {
                let mut fields = Fields::default();
                event.record(&mut fields);
                self.0.lock().unwrap().push(fields.0);
            }
        }
    }

    #[test]
    fn simulator_logs_authorize_bytes_and_bucket_get_name() {
        let capture = Capture::default();
        let subscriber = tracing_subscriber::registry().with(capture.clone());
        tracing::subscriber::with_default(subscriber, || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    let client = crate::Client::new(
                        "000000000000000000000000",
                        "key",
                        crate::ClientOptions::new()
                            .with_transport(Arc::new(crate::transport::Simulator::new()))
                            .with_danger_accept_any_host(),
                    )
                    .await
                    .unwrap();
                    let _ = client.buckets().get("capture-bucket").await;
                });
        });
        let events = capture.0.lock().unwrap();
        assert!(
            events.iter().any(|fields| fields
                .get("bucket_name")
                .is_some_and(|v| v == "Some(\"capture-bucket\")")
                && fields.get("status").is_some_and(|v| v == "None")),
            "missing bucket get debug event: {events:?}"
        );
        assert!(
            events.iter().any(|fields| fields
                .get("path")
                .is_some_and(|v| v == "Some(\"b2_authorize_account\")")
                && fields.get("status").is_some_and(|v| v == "Some(200)")
                && fields
                    .get("bytes")
                    .is_some_and(|v| v.starts_with("Some(") && v != "Some(0)")),
            "missing authorize response byte count: {events:?}"
        );
    }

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
