# Backblaze B2 SDK for Rust

[![CI](https://github.com/backblaze-labs/b2-sdk-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/backblaze-labs/b2-sdk-rust/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/backblaze.svg)](https://crates.io/crates/backblaze)
[![docs.rs](https://img.shields.io/docsrs/backblaze)](https://docs.rs/backblaze)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A Rust SDK for [Backblaze B2 Cloud Storage](https://www.backblaze.com/cloud-storage), currently
incubating in [Backblaze Labs](https://github.com/backblaze-labs).

Minimum supported Rust version: **1.88.0**.

## Install

```toml
[dependencies]
backblaze = { version = "0.1", features = ["unstable-data-plane"] }
tokio = { version = "1", features = ["rt-multi-thread", "macros"] }
```

File operations, application-key management, native download URLs, transfer progress, sync,
file encryption, and notification APIs require the off-by-default `unstable-data-plane`
feature; see [Preview APIs](#preview-apis). The default `reqwest-backend` feature supplies HTTP
transport — drop it with `default-features = false` to supply a custom transport instead.

## Quick start

```rust
use backblaze::{Client, ClientOptions, UploadOptions};
use bytes::Bytes;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let id = std::env::var("B2_APPLICATION_KEY_ID")?;
    let key = std::env::var("B2_APPLICATION_KEY")?;
    let client = Client::new(id, key, ClientOptions::new()).await?;

    let bucket = client.buckets().get("my-app-data").await?;
    let uploaded = client
        .files()
        .upload(
            &bucket.bucket_id,
            "hello.txt",
            Bytes::from_static(b"Hello, B2!"),
            UploadOptions::default(),
        )
        .await?;

    println!("Uploaded version {}", uploaded.into_version().file_id);
    Ok(())
}
```

The full, runnable version of this example — including a download and cleanup — is checked in
as [`examples/usage_first_transfer.rs`](examples/usage_first_transfer.rs):

```bash
cargo run --example usage_first_transfer --features unstable-data-plane
```

See the [usage guide](docs/usage-guide.md) for prerequisites, every operation below worked
through end to end, and the capabilities each one needs.

## Features

Each of these needs `unstable-data-plane` unless noted; see the linked section of the
[usage guide](docs/usage-guide.md) for the full walkthrough.

### Buckets

```rust
let bucket = client.buckets().get("my-bucket").await?;
println!("{}: {}", bucket.bucket_name, bucket.bucket_id);
```

See [Work with buckets](docs/usage-guide.md#work-with-buckets). Bucket lookup does not require
`unstable-data-plane`.

### Uploads

```rust
let source = UploadFile::open(path).await?;
let options = UploadOptions::default()
    .with_part_size(10_000_000)
    .with_concurrency(2)
    .with_resume(true);
let result = client.files().upload(&bucket_id, name, source, options).await?;
```

See [Upload files](docs/usage-guide.md#upload-files). Upload, download, and parallel-download
options accept an optional `with_progress` callback. Updates may coalesce, and the terminal
update can accompany an error; check the transfer result. Unknown lengths use `-1`. A callback
panic disables further callbacks, and forced cancellation initiates the terminal callback
asynchronously.

### Downloads

```rust
let mut reader = client.files().download_by_id(&file_id, DownloadOptions::default()).await?;
reader.read_to_end(&mut body).await?;
```

See [Download files](docs/usage-guide.md#download-files). Name-based downloads preserve `.`
and `..` segments because [B2 uses flat file names](https://www.backblaze.com/docs/cloud-storage-files).
Native URL strings also preserve them, but [some URL parsers normalize dot segments](https://url.spec.whatwg.org/#path-state),
which can address a different object or bucket. Send native URLs with a client that preserves
the raw path; otherwise use download-by-ID.

### Application keys

```rust
let stream = client.keys().list(None)?;
```

See [Manage application keys](docs/usage-guide.md#manage-application-keys).

### Server-side encryption

```rust
let options = UploadOptions::default().with_sse_b2();
// or, for SSE-C:
let options = UploadOptions::default().with_customer_key(SseCustomerKey::new(key));
```

See [Encrypt files server-side](docs/usage-guide.md#encrypt-files-server-side). `with_sse_b2()`
can also be set as a bucket default with `DefaultServerSideEncryption::sse_b2()`; omitting an
upload encryption option inherits the bucket default, it does not disable encryption. For
SSE-C, keep the original key safe — keyed metadata reads use `head_by_id` or `head_by_name`.

## Preview APIs

The APIs above, plus bucket replication, Object Lock, event notifications, and sync, are preview
APIs and may change before they leave `unstable-data-plane`. Generic retry and HTTP transport
APIs are part of the foundation and are stable now. See the [feature specs](docs/product-specs/README.md)
for the current scope of each.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Report security issues privately as described in
[SECURITY.md](SECURITY.md). Everyone taking part follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

[MIT](LICENSE)
