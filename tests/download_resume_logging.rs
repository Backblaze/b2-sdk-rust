#![cfg(all(feature = "logging", feature = "unstable-data-plane"))]

use backblaze::files::download::DownloadOptions;
use backblaze::transport::{BoxFuture, HttpTransport, ResponseBody, TransportError};
use backblaze::types::FileId;
use backblaze::{Client, ClientOptions};
use bytes::Bytes;
use futures_util::StreamExt;
use http::{Request, Response};
use std::io::{self, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Default)]
struct InterruptedDownload(AtomicUsize);

impl HttpTransport for InterruptedDownload {
    fn execute(&self, _: Request<Bytes>) -> BoxFuture<'_, Result<Response<Bytes>, TransportError>> {
        Box::pin(async {
            Ok(Response::new(Bytes::from_static(include_bytes!(
                "../src/transport/fixtures/authorize_account_master.json"
            ))))
        })
    }

    fn execute_stream(
        &self,
        request: Request<Bytes>,
    ) -> BoxFuture<'_, Result<Response<ResponseBody>, TransportError>> {
        let first = self.0.fetch_add(1, Ordering::SeqCst) == 0;
        let response = if first {
            let body: ResponseBody = Box::pin(futures_util::stream::iter([
                Ok(Bytes::from_static(b"ab")),
                Err(TransportError::new("connection dropped")),
            ]));
            Response::builder()
                .status(200)
                .header("content-length", "3")
                .header("x-bz-file-id", "file-id")
                .body(body)
                .unwrap()
        } else {
            assert_eq!(request.headers()["range"], "bytes=2-");
            let body: ResponseBody =
                Box::pin(futures_util::stream::iter([Ok(Bytes::from_static(b"c"))]));
            Response::builder()
                .status(206)
                .header("content-length", "1")
                .header("content-range", "bytes 2-2/3")
                .body(body)
                .unwrap()
        };
        Box::pin(async move { Ok(response) })
    }
}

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

#[tokio::test(start_paused = true)]
async fn resumed_download_logs_attempt_and_budget() {
    let client = Client::new(
        "id",
        "key",
        ClientOptions::new().with_transport(Arc::new(InterruptedDownload::default())),
    )
    .await
    .unwrap();
    let mut reader = client
        .files()
        .download_by_id(&FileId::new("file-id").unwrap(), DownloadOptions::default())
        .await
        .unwrap();
    assert_eq!(
        reader.next().await.unwrap().unwrap(),
        Bytes::from_static(b"ab")
    );

    let output = Arc::new(Mutex::new(Vec::new()));
    let captured = output.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .without_time()
        .with_writer(move || Capture(captured.clone()))
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    assert_eq!(
        reader.next().await.unwrap().unwrap(),
        Bytes::from_static(b"c")
    );
    assert!(reader.next().await.is_none());
    let log = String::from_utf8(output.lock().unwrap().clone()).unwrap();
    let resume = log
        .lines()
        .find(|line| line.contains("file_id=Some(\"file-id\")"))
        .expect("missing resume event");
    assert!(resume.contains("attempt=Some(0)"), "{resume}");
    assert!(resume.contains("max_attempts=Some(20)"), "{resume}");
}
