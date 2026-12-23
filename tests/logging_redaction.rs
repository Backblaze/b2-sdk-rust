#![cfg(all(
    feature = "logging",
    feature = "simulator",
    feature = "unstable-data-plane"
))]

use backblaze::encryption::SseCustomerKey;
use backblaze::files::download::DownloadOptions;
use backblaze::transport::{ScriptedFailure, Simulator};
use backblaze::types::BucketName;
use backblaze::{Client, ClientOptions, UploadOptions};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytes::Bytes;
use futures_util::StreamExt;
use md5::{Digest, Md5};
use std::cell::RefCell;
use std::io::{self, Write};
use std::sync::{Arc, Mutex, Once};
use std::time::Duration;

thread_local! {
    static OUTPUT: RefCell<Arc<Mutex<Vec<u8>>>> = RefCell::new(Arc::new(Mutex::new(Vec::new())));
}

struct Capture;
impl Write for Capture {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        OUTPUT.with(|output| output.borrow().lock().unwrap().extend_from_slice(bytes));
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn capture() -> Arc<Mutex<Vec<u8>>> {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let subscriber = tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::new("backblaze=debug"))
            .with_ansi(false)
            .without_time()
            .with_writer(|| Capture)
            .finish();
        tracing::subscriber::set_global_default(subscriber).unwrap();
    });
    let output = Arc::new(Mutex::new(Vec::new()));
    OUTPUT.with(|slot| *slot.borrow_mut() = output.clone());
    output
}

fn captured(output: &Arc<Mutex<Vec<u8>>>) -> String {
    String::from_utf8(output.lock().unwrap().clone()).unwrap()
}

#[tokio::test]
async fn streaming_download_logs_request_completion_and_failure() {
    let simulator = Simulator::new();
    let bucket = simulator.seed("logging-stream-bucket");
    let client = Client::new(
        "id",
        "key",
        ClientOptions::new()
            .with_transport(Arc::new(simulator))
            .with_danger_accept_any_host(),
    )
    .await
    .unwrap();
    let key = SseCustomerKey::new([42; 32]);
    let uploaded = client
        .files()
        .upload(
            &bucket,
            "stream-file",
            Bytes::from_static(b"data"),
            UploadOptions::default().with_customer_key(key.clone()),
        )
        .await
        .unwrap();
    let output = capture();
    let mut reader = client
        .files()
        .download_by_id(
            &uploaded.file_id,
            DownloadOptions::default().with_sse_customer_key(key),
        )
        .await
        .unwrap();
    assert_eq!(
        reader.next().await.unwrap().unwrap(),
        Bytes::from_static(b"data")
    );
    let error = match client
        .files()
        .download_by_id(&uploaded.file_id, DownloadOptions::default())
        .await
    {
        Ok(_) => panic!("keyless SSE-C download succeeded"),
        Err(error) => error,
    };
    assert_eq!(error.status(), Some(403));
    let logs = captured(&output);
    let path = "path=Some(\"/b2api/v4/b2_download_file_by_id\")";
    assert!(
        logs.lines().any(|line| line.contains("DEBUG")
            && line.contains(path)
            && line.contains("status=None")),
        "missing streaming request: {logs}"
    );
    assert!(
        logs.lines().any(|line| line.contains("DEBUG")
            && line.contains(path)
            && line.contains("status=Some(200)")),
        "missing streaming completion: {logs}"
    );
    assert!(
        logs.lines().any(|line| line.contains("WARN")
            && line.contains(path)
            && line.contains("status=Some(403)")),
        "missing streaming failure: {logs}"
    );
}

#[tokio::test]
async fn authorize_logs_request_completion_and_terminal_failure() {
    let simulator = Simulator::with_credentials("id", "key");
    let output = capture();
    let options = || {
        ClientOptions::new()
            .with_transport(Arc::new(simulator.clone()))
            .with_danger_accept_any_host()
    };
    Client::new("id", "key", options()).await.unwrap();
    let error = match Client::new("id", "wrong-key", options()).await {
        Ok(_) => panic!("wrong credentials authorized"),
        Err(error) => error,
    };
    assert_eq!(error.status(), Some(401));
    let logs = captured(&output);
    let path = "path=Some(\"b2_authorize_account\")";
    assert!(
        logs.lines().any(|line| line.contains("DEBUG")
            && line.contains(path)
            && line.contains("status=None")),
        "missing authorize request: {logs}"
    );
    assert!(
        logs.lines().any(|line| line.contains("DEBUG")
            && line.contains(path)
            && line.contains("status=Some(200)")),
        "missing authorize completion: {logs}"
    );
    assert!(
        logs.lines().any(|line| line.contains("WARN")
            && line.contains(path)
            && line.contains("status=Some(401)")),
        "missing authorize failure: {logs}"
    );
}

#[tokio::test]
async fn upload_http_error_is_warned() {
    let simulator = Simulator::new().with_failures(vec![ScriptedFailure::new(
        "b2_upload_file",
        1,
        403,
        "access_denied",
        "denied",
    )]);
    let bucket = simulator.seed("logging-upload-error");
    let client = Client::new(
        "id",
        "key",
        ClientOptions::new()
            .with_transport(Arc::new(simulator))
            .with_danger_accept_any_host(),
    )
    .await
    .unwrap();
    let output = capture();
    let error = client
        .files()
        .upload(
            &bucket,
            "denied-file",
            Bytes::from_static(b"data"),
            UploadOptions::default(),
        )
        .await
        .unwrap_err();
    assert_eq!(error.status(), Some(403));
    let logs = captured(&output);
    assert!(
        logs.lines().any(|line| line.contains("WARN")
            && line.contains("/upload/file/")
            && line.contains("status=Some(403)")),
        "HTTP upload failure logged as success: {logs}"
    );
}

#[tokio::test]
async fn known_bucket_and_file_names_are_logged() {
    let simulator = Simulator::new();
    let bucket = simulator.seed("logging-name-bucket");
    let client = Client::new(
        "id",
        "key",
        ClientOptions::new()
            .with_transport(Arc::new(simulator))
            .with_danger_accept_any_host(),
    )
    .await
    .unwrap();
    let output = capture();
    client.buckets().get("logging-name-bucket").await.unwrap();
    client
        .files()
        .upload(
            &bucket,
            "named-file",
            Bytes::from_static(b"data"),
            UploadOptions::default(),
        )
        .await
        .unwrap();
    let mut reader = client
        .files()
        .download_content(
            &BucketName::new("logging-name-bucket").unwrap(),
            "named-file",
            DownloadOptions::default(),
        )
        .await
        .unwrap();
    assert_eq!(
        reader.next().await.unwrap().unwrap(),
        Bytes::from_static(b"data")
    );
    let logs = captured(&output);
    assert!(
        logs.contains("bucket_name=Some(\"logging-name-bucket\")"),
        "missing known bucket name: {logs}"
    );
    assert!(
        logs.contains("file_name=Some(\"named-file\")"),
        "missing known file name: {logs}"
    );
}

#[tokio::test]
async fn wire_credentials_never_appear_in_tracing_output() {
    let output = capture();

    let key_id = "logging-test-id";
    let application_key = "logging-test-application-key";
    let customer_key = [42_u8; 32];
    let expected = [
        STANDARD.encode(customer_key),
        STANDARD.encode(Md5::digest(customer_key)),
        STANDARD.encode(format!("{key_id}:{application_key}")),
        application_key.to_owned(),
        "simulator-token".to_owned(),
        "simulator-upload-token".to_owned(),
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
    let uploaded = client
        .files()
        .upload(
            &bucket,
            "logging-test-file",
            Bytes::from_static(b"content"),
            UploadOptions::default().with_customer_key(SseCustomerKey::new(customer_key)),
        )
        .await
        .unwrap();
    let download_error = match client
        .files()
        .download_by_id(&uploaded.file_id, DownloadOptions::default())
        .await
    {
        Ok(_) => panic!("keyless SSE-C download succeeded"),
        Err(error) => error,
    };
    assert_eq!(download_error.status(), Some(403));
    let missing_error = client
        .buckets()
        .get("logging-missing-bucket")
        .await
        .unwrap_err();
    assert_eq!(missing_error.status(), Some(404));
    let captured = captured(&output);
    if std::env::var_os("RUST_LOG").is_some() {
        println!("captured tracing output:\n{captured}");
    }
    assert!(captured.contains("request"));
    assert!(captured.contains("request failed or retrying"));
    assert!(captured.contains("503"));
    assert!(captured.contains("/upload/file/"));
    assert!(captured.contains("backoff_ms=Some"));
    assert!(captured.contains("status=Some(401)"));
    assert!(
        captured.lines().any(|line| line.contains("WARN")
            && line.contains("b2_download_file_by_id")
            && line.contains("status=Some(403)")),
        "SSE-C failure has no warning: {captured}"
    );
    assert!(
        captured.lines().any(|line| line.contains("WARN")
            && line.contains("bucket_name=Some(\"logging-missing-bucket\")")
            && line.contains("status=Some(404)")),
        "terminal bucket failure has no warning: {captured}"
    );
    for wire_value in expected {
        println!("checked wire form: {wire_value}");
        assert!(
            !captured.contains(&wire_value),
            "wire credential appeared in tracing output"
        );
    }
    // These six known wire/raw forms do not prove that no unanticipated form leaks.
}
