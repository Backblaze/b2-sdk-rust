#![cfg(all(
    feature = "logging",
    feature = "simulator",
    feature = "unstable-data-plane"
))]

use backblaze::encryption::SseCustomerKey;
use backblaze::transport::{ScriptedFailure, Simulator};
use backblaze::{Client, ClientOptions, UploadOptions};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytes::Bytes;
use md5::{Digest, Md5};
use std::io::{self, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Capture(Arc<Mutex<Vec<u8>>>);
impl Write for Capture {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn wire_credentials_never_appear_in_tracing_output() {
    let output = Arc::new(Mutex::new(Vec::new()));
    let sink = output.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new("backblaze=debug"))
        .with_ansi(false)
        .without_time()
        .with_writer(move || Capture(sink.clone()))
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let key_id = "logging-test-id";
    let application_key = "logging-test-application-key";
    let customer_key = [42_u8; 32];
    let expected = [
        STANDARD.encode(customer_key),
        STANDARD.encode(Md5::digest(customer_key)),
        STANDARD.encode(format!("{key_id}:{application_key}")),
        "simulator-token".to_owned(),
    ];
    let simulator = Simulator::with_credentials(key_id, application_key).with_failures(vec![
        ScriptedFailure::new("b2_list_buckets", 1, 503, "service_unavailable", "retry"),
        ScriptedFailure::new("b2_list_buckets", 2, 401, "bad_auth_token", "refresh"),
        ScriptedFailure::new("b2_upload_file", 1, 429, "too_many_requests", "retry"),
        ScriptedFailure::new("b2_upload_file", 2, 503, "service_unavailable", "renew"),
    ]);
    let bucket = simulator.seed("logging-test-bucket");
    let mut policy = backblaze::retry::RetryPolicy::default();
    policy.base = Duration::from_millis(10);
    policy.cap = Duration::from_millis(10);
    let client = Client::new(
        key_id,
        application_key,
        ClientOptions::new()
            .with_transport(Arc::new(simulator))
            .with_danger_accept_any_host()
            .retry_policy(policy),
    )
    .await
    .unwrap();
    client.buckets().get("logging-test-bucket").await.unwrap();
    client
        .files()
        .upload(
            &bucket,
            "logging-test-file",
            Bytes::from_static(b"content"),
            UploadOptions::default().with_customer_key(SseCustomerKey::new(customer_key)),
        )
        .await
        .unwrap();
    drop(_guard);
    let captured = String::from_utf8(output.lock().unwrap().clone()).unwrap();
    if std::env::var_os("RUST_LOG").is_some() {
        println!("captured tracing output:\n{captured}");
    }
    assert!(captured.contains("request"));
    assert!(captured.contains("request failed or retrying"));
    assert!(captured.contains("503"));
    assert!(captured.contains("/upload/file/"));
    assert!(captured.contains("backoff_ms=Some"));
    assert!(captured.contains("status=Some(401)"));
    for wire_value in expected {
        println!("checked wire form: {wire_value}");
        assert!(
            !captured.contains(&wire_value),
            "wire credential appeared in tracing output"
        );
    }
    // This checks these four wire forms; it cannot prove that no unanticipated form leaks.
}
