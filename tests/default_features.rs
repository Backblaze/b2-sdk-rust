#![cfg(feature = "unstable-data-plane")]
//! Default-feature upload and download through a test-local HTTP transport.

use backblaze::files::download::DownloadOptions;
use backblaze::files::upload::UploadOptions;
use backblaze::transport::{BoxFuture, HttpTransport, RequestBody, ResponseBody, TransportError};
use backblaze::types::BucketId;
use backblaze::{Client, ClientOptions};
use bytes::Bytes;
use futures_util::StreamExt;
use http::{Request, Response};
use std::sync::{Arc, Mutex};

#[test]
fn default_features_keep_compatibility_alias_enabled() {
    const {
        assert!(cfg!(feature = "reqwest-backend"));
    }
}

#[derive(Debug, Default)]
struct RoundTripTransport {
    stored: Mutex<Option<Bytes>>,
}

impl HttpTransport for RoundTripTransport {
    fn execute(
        &self,
        request: Request<Bytes>,
    ) -> BoxFuture<'_, Result<Response<Bytes>, TransportError>> {
        let path = request.uri().path();
        let body = if path.ends_with("b2_authorize_account") {
            include_str!("../src/transport/fixtures/authorize_account_master.json").to_owned()
        } else if path.ends_with("b2_get_upload_url") {
            serde_json::json!({
                "bucketId": "4a48fe8875c6214145260818",
                "uploadUrl": "https://pod-000-1000-00.backblaze.com/upload/file/1",
                "authorizationToken": "upload-token"
            })
            .to_string()
        } else {
            panic!("unexpected API request: {path}");
        };
        Box::pin(async move { Ok(Response::new(Bytes::from(body))) })
    }

    fn execute_upload(
        &self,
        request: Request<RequestBody>,
    ) -> BoxFuture<'_, Result<Response<Bytes>, TransportError>> {
        Box::pin(async move {
            let mut stream = request.into_body();
            let mut body = Vec::new();
            while let Some(chunk) = stream.next().await {
                body.extend_from_slice(&chunk.expect("upload body"));
            }
            assert_eq!(body, b"abc");
            *self.stored.lock().unwrap() = Some(Bytes::from(body));
            Ok(Response::new(Bytes::from_static(include_bytes!(
                "fixtures/v4/upload_file.json"
            ))))
        })
    }

    fn execute_stream(
        &self,
        request: Request<Bytes>,
    ) -> BoxFuture<'_, Result<Response<ResponseBody>, TransportError>> {
        assert!(request.uri().path().ends_with("b2_download_file_by_id"));
        let bytes = self
            .stored
            .lock()
            .unwrap()
            .clone()
            .expect("upload before download");
        let body: ResponseBody = Box::pin(futures_util::stream::once(async move { Ok(bytes) }));
        Box::pin(async move {
            Ok(Response::builder()
                .status(200)
                .header("content-length", 3)
                .header("content-type", "text/plain")
                .header("x-bz-content-sha1", "a9993e364706816aba3e25717850c26c9cd0d89d")
                .header("x-bz-file-id", "4_z4a48fe8875c6214145260818_f000000000000000a_d20261101_m000000_c000_v0001000_t0000")
                .body(body)
                .unwrap())
        })
    }
}

#[tokio::test]
async fn default_features_upload_and_download() {
    let transport = Arc::new(RoundTripTransport::default());
    let client = Client::new(
        "id",
        "secret",
        ClientOptions::new().with_transport(transport),
    )
    .await
    .unwrap();
    let bucket = BucketId::new("4a48fe8875c6214145260818").unwrap();
    let uploaded = client
        .files()
        .upload(
            &bucket,
            "dir/a b.txt",
            Bytes::from_static(b"abc"),
            UploadOptions::default().with_content_type("text/plain"),
        )
        .await
        .unwrap();
    let mut download = client
        .files()
        .download_by_id(&uploaded.file_id, DownloadOptions::default())
        .await
        .unwrap();
    let mut actual = Vec::new();
    while let Some(chunk) = download.next().await {
        actual.extend_from_slice(&chunk.unwrap());
    }
    assert_eq!(actual, b"abc");
}
