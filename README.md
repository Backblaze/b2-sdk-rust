# Backblaze B2 SDK for Rust

[![CI](https://github.com/Backblaze/b2-sdk-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/Backblaze/b2-sdk-rust/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/backblaze.svg)](https://crates.io/crates/backblaze)
[![docs.rs](https://img.shields.io/docsrs/backblaze)](https://docs.rs/backblaze)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A Rust SDK for [Backblaze B2 Cloud Storage](https://www.backblaze.com/cloud-storage).

Minimum supported Rust version: **1.88.0**.

## Install

```toml
[dependencies]
backblaze = "0.1"
tokio = { version = "1", features = ["rt-multi-thread", "macros", "io-util"] }
bytes = "1" # the quick start uses `bytes::Bytes`
```

File operations and the default `reqwest-backend` HTTP transport are available without extra
feature flags. Use `default-features = false` to opt out of the default feature set.

## Quick start

```rust
use backblaze::files::download::DownloadOptions;
use backblaze::{Client, ClientOptions, UploadOptions};
use bytes::Bytes;
use tokio::io::AsyncReadExt;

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

    let mut reader = client.files()
        .download_by_id(&uploaded.version().file_id, DownloadOptions::default())
        .await?;
    let mut received = Vec::new();
    reader.read_to_end(&mut received).await?;
    assert_eq!(received, b"Hello, B2!");
    println!("Uploaded and downloaded version {}", uploaded.into_version().file_id);
    Ok(())
}
```

The full, runnable version of this example — including a download and cleanup — is checked in
as [`examples/usage_first_transfer.rs`](examples/usage_first_transfer.rs):

```bash
cargo run --example usage_first_transfer
```

See the [usage guide](docs/usage-guide.md) for prerequisites, every operation below worked
through end to end, and the capabilities each one needs.

## Features

These capabilities are enabled by default; see the linked section of the
[usage guide](docs/usage-guide.md) for the full walkthrough.

### Buckets

```rust
let bucket = client.buckets().get("my-bucket").await?;
println!("{}: {}", bucket.bucket_name, bucket.bucket_id);
```

See [Work with buckets](docs/usage-guide.md#work-with-buckets).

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

## Cargo features

The `unstable-data-plane` feature is enabled by default. When using `default-features = false`,
enable it explicitly for file operations and related APIs. See the [feature specs](docs/product-specs/README.md)
for the current scope of each.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Report security issues privately as described in
[SECURITY.md](SECURITY.md). Everyone taking part follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

[MIT](LICENSE)
