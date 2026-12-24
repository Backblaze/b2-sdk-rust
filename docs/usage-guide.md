# How to Use the Backblaze B2 Rust SDK

This guide describes [backblaze 0.1.2](https://crates.io/crates/backblaze/0.1.2).

> **Note:** File operations, keys, sync, URLs, encryption, notifications and advanced bucket settings are enabled by default. When disabling default features, enable `unstable-data-plane` explicitly to use them.

The Backblaze B2 Rust SDK uses the B2 Native API. Create an asynchronous `Client` with an application key ID, application key and `ClientOptions`; the constructor authorizes or restores a session, and the client shares that session across its service clients. Operations return `Result`, and transfers run on Tokio. The SDK is maintained in [Backblaze/b2-sdk-rust](https://github.com/Backblaze/b2-sdk-rust).

If your application needs the AWS SDK interface or S3 Signature Version 4, use an S3-compatible client configured for B2 instead. Native download authorization from this SDK is a different mechanism. Because this is a pre-1.0 crate, pin your dependency and review release notes before upgrading.

## Before you start

Use Rust 1.88 or newer, a Tokio runtime, an existing B2 bucket and an application key with the permissions needed for your operations. Prefer a scoped key. The first transfer needs bucket lookup, file write and read, and version deletion permissions.

In the Backblaze web console, create a bucket and an application key; save the key ID and the secret when the key is created. Grant only the capabilities needed: `listBuckets` for bucket lookup, `writeFiles` for upload, `readFiles` for download, and `deleteFiles` for version cleanup. Listing files requires `listFiles`; managing keys requires the corresponding key-management capabilities.

Set `B2_APPLICATION_KEY_ID`, `B2_APPLICATION_KEY`, and `B2_BUCKET_NAME` in the environment. The example reads these variables explicitly. Do not hard-code or print the application key.

Use a private bucket dedicated to experiments and a scoped application key. Creating keys, modifying replication or applying Object Lock requires additional capabilities and can change account resources. The SDK does not automatically load a `.env` file or these variables; the first example reads them explicitly. Keep credentials out of source control and logs.

## Install the SDK

Install with `cargo add backblaze`. For a reproducible application dependency, pin `backblaze = { version = "=0.1.2" }`. Add Tokio with runtime, macros and I/O support, and add `bytes` when using `Bytes` directly.

| Feature | Availability | Purpose |
| --- | --- | --- |
| `http` | Default | HTTP transport based on reqwest. |
| `reqwest-backend` | Deprecated alias | Enables `http` for migration. |
| `unstable-data-plane` | Default | File operations and associated APIs. |
| `simulator` | Opt in | In-process transport for offline tests; enable the data-plane feature too if defaults are disabled. |

The default `http` feature supplies HTTP transport. See [Cargo.toml](../Cargo.toml) for feature definitions.

For an application using these examples, enable Tokio’s `macros`, `rt-multi-thread`, and `io-util` features. Add `futures-util` to consume listing streams, `bytes` when constructing an in-memory body, and `http` for the request-handler example. The `simulator` feature is separate and intended for offline testing.

## Make your first transfer

The complete [first-transfer example](../examples/usage_first_transfer.rs) looks up the bucket, uploads unique content, downloads the returned version by ID and deletes that version. Run it from the SDK checkout with `cargo run --example usage_first_transfer`.

This performs real B2 operations. The example attempts deletion after a successful upload even if download fails. If cleanup fails, inspect the bucket for the version. Check the read result and `DownloadReader::verification()`; whole-file verification can be unavailable. A failed multipart upload can also leave an unfinished upload.

The complete example below is compiled in [usage_workflows.rs](../examples/usage_workflows.rs) and is also runnable as [usage_first_transfer.rs](../examples/usage_first_transfer.rs). It creates a unique object name, compares the returned bytes, and attempts to delete the exact uploaded version. A successful compilation does not execute the example or establish that your key has the required permissions.

```rust
//! Upload, read, and delete one version in an existing bucket.
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use backblaze::files::download::DownloadOptions;
    use backblaze::{Client, ClientOptions, UploadOptions};
    use bytes::Bytes;
    use tokio::io::AsyncReadExt;

    let id = std::env::var("B2_APPLICATION_KEY_ID")?;
    let key = std::env::var("B2_APPLICATION_KEY")?;
    let bucket_name = std::env::var("B2_BUCKET_NAME")?;
    let client = Client::new(id, key, ClientOptions::new()).await?;
    let bucket = client.buckets().get(&bucket_name).await?;
    let name = format!(
        "rust-sdk-guide/{}-{}.txt",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    );
    let files = client.files();
    let uploaded = files
        .upload(
            &bucket.bucket_id,
            &name,
            Bytes::from_static(b"Hello from B2!\n"),
            UploadOptions::default(),
        )
        .await?;
    let version = uploaded.into_version();
    let transfer: Result<(), Box<dyn std::error::Error>> = async {
        let mut reader = files
            .download_by_id(&version.file_id, DownloadOptions::default())
            .await?;
        let mut contents = Vec::new();
        reader.read_to_end(&mut contents).await?;
        if contents != b"Hello from B2!\n" {
            return Err("downloaded bytes differ".into());
        }
        println!(
            "Read {} bytes; verification: {:?}",
            contents.len(),
            reader.verification()
        );
        Ok(())
    }
    .await;
    let cleanup = files
        .delete_version(&version.file_id, &name, Default::default())
        .await;
    if let Err(error) = &cleanup {
        eprintln!("Could not delete example version {name}: {error}");
    }
    transfer?;
    cleanup?;
    Ok(())
}

```

Each subsequent Rust block is a function extracted from [usage_workflows.rs](../examples/usage_workflows.rs). Supply a client and IDs from your application; functions are examples, not automatic setup or cleanup. They may create or modify real resources when called. The companion file compiles with default features.

## Work with buckets

`client.buckets()` returns a `BucketsClient`. Use `get`, `list`, `create`, `update`, and `delete` with the types in [buckets](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/buckets/mod.rs). Creation first looks for the name and returns an existing bucket without applying creation attributes. Inspect `CreatedBucket.existed`. With `BucketUpdate`, supply only settings you intend to change. Start with `BucketCreate::default()` or `BucketUpdate::default()` and assign the fields you need. In 0.2.0, `with_cors_rules`, `with_lifecycle_rules`, and `with_replication_configuration` return the request parameters directly. CORS, lifecycle, replication, and Object Lock enablement fields on both request types will require `unstable-data-plane`. See [Upgrading](upgrading.md#020) for migration examples.

A bucket name identifies the bucket to people; operations such as uploads take its `BucketId`. Listing is constrained by the authorization granted to the key. When updating configuration, choose only the fields you mean to change and consider revision-based concurrency when another actor might update the bucket. Invalid CORS, lifecycle, replication, or default-retention settings now fail before an HTTP request with `ErrorKind::InvalidConfig` and no status; callers matching the former server `ErrorKind::Api`/HTTP 400 response should handle the local error.

```rust
use backblaze::{Client, Error};

async fn buckets(client: &Client, name: &str) -> Result<(), Error> {
    let bucket = client.buckets().get(name).await?;
    println!("Bucket {}: {}", bucket.bucket_name, bucket.bucket_id);
    Ok(())
}
```

## Upload files

`client.files().upload` accepts an `UploadBody`, bucket ID, name and `UploadOptions`. Use `Bytes` for small in-memory content or `UploadFile::open` for a replayable local file. Inspect `UploadResult::whole_file_verification()` to distinguish verified from unavailable whole-file verification. [Upload API](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/files/upload.rs)

Both `Bytes` and the `UploadFile` returned by `UploadFile::open(path).await?` implement `UploadBody` and can be passed directly. Upload returns `UploadResult`: `result.version()` borrows its `FileVersion`, while `result.into_version()` consumes the result and returns the version.

Set `part_size` and `concurrency` for multipart transfers. Known-length single-pass multipart sources retain one part buffer at a time; oversized chunks crossing a boundary spill to a temporary file. Replayable sources can keep multiple parts in flight without part buffers. Non-final parts must satisfy the B2 minimum. The authorization response reports the account's minimum and recommended part sizes. B2 requires non-final parts of at least 5 MB (5,000,000 bytes) and allows at most 10,000 parts, so choose a `part_size` of at least the file size divided by 10,000; a 2 GB file at 10 MB parts is about 200 parts. The SDK rejects a `part_size` outside 5 MB to 5 GB (5,000,000 to 5,000,000,000 bytes) with `ErrorKind::InvalidConfig` before sending a request.

The following example opens a local file and selects a part size and concurrency. It enables resume so a compatible unfinished transfer can be reused. The returned result contains the file version and an explicit whole-file verification state; do not treat unavailable verification as a checksum match.

```rust
use backblaze::{Client, UploadFile, UploadOptions};
use backblaze::types::BucketId;
use std::path::Path;

async fn upload(
    client: &Client,
    bucket: &BucketId,
    path: &Path,
    name: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let source = UploadFile::open(path).await?;
    let options = UploadOptions::default()
        .with_part_size(10_000_000)
        .with_concurrency(2)
        .with_resume(true);
    let result = client.files().upload(bucket, name, source, options).await?;
    let _version_id = &result.version().file_id;
    println!(
        "Whole-file verification: {:?}",
        result.whole_file_verification()
    );
    Ok(())
}
```

### Resume a failed multipart upload

Use `UploadOptions::with_resume(true)` with a replayable source and the original part layout and metadata. Resume verifies compatibility before reusing parts. SSE-C resume also needs a stable matching customer key ID. Keep the original source unchanged. An error can expose an unfinished ID through `Error::orphaned_file_id()`. [Resume implementation](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/files/large_upload.rs) After a crash or restart, call `upload` again with the same bucket, name, source and options; with resume enabled the SDK lists unfinished uploads for that bucket and name and reuses a compatible one, so you do not need to keep the unfinished file ID yourself.

Keep the original file and options stable between attempts. Resume applies to multipart uploads, and a mismatch can cause an error rather than reuse. A resumed upload reports whole-file verification as unavailable, and in 0.1.2 its progress callback can stop short of the total even though the upload completes ([#301](https://github.com/Backblaze/b2-sdk-rust/issues/301)). A lost response can leave an uncertain remote outcome; inspect errors before retrying or cleaning up.

### Stream uploads

A single-pass source can be wrapped in `UploadStream`; its stream must yield byte chunks in the form required by `UploadStream::new`. The SDK buffers the current multipart part for retries; it cannot recreate arbitrary earlier source data. Oversized chunks crossing a part boundary spill to a temporary file. A stream large enough to upload in parts reports whole-file verification as unavailable; a small stream sent as one part is verified.

### Cancel failed uploads

Multipart cleanup depends on the upload options and source. A known-length replayable upload with resume enabled remains unfinished after failure or cancellation so it can be resumed. For fresh non-replayable or unknown-length sources, cancellation on failure is best effort; on future drop it also depends on the runtime remaining available. For manual recovery, inspect an unfinished ID reported on an error and use `list_unfinished_large_files` or `cancel_large_file`. Compose and sync have their own cancellation handles. [Upload API](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/files/upload.rs)

## Download files

```rust
use backblaze::Client;
use std::path::Path;

async fn download_name(
    client: &Client,
    bucket: &str,
    name: &str,
    path: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    use backblaze::files::download::DownloadOptions;
    use backblaze::types::BucketName;
    let bucket = BucketName::new(bucket)?;
    let options =
        DownloadOptions::default().with_progress(|done, total| println!("{done} / {total:?}"));
    let mut reader = client
        .files()
        .download_content(&bucket, name, options)
        .await?;
    let mut output = tokio::fs::File::create(path).await?;
    tokio::io::copy(&mut reader, &mut output).await?;
    println!("Verification: {:?}", reader.verification());
    Ok(())
}
```

`FilesClient::download_content(&self, bucket: &BucketName, name: &str, options: DownloadOptions) -> Result<DownloadReader, Error>` downloads by name. Construct `backblaze::types::BucketName` with fallible `BucketName::new`; use `DownloadOptions::with_progress` and `tokio::io::copy` to stream to disk as shown by `download_name` in [usage_workflows.rs](../examples/usage_workflows.rs). Read to completion and inspect verification.


Read by bucket name and object name for the currently visible version, or by file ID for an exact version. Both methods return an async reader. Consume the reader and handle I/O errors before inspecting the verification status; obtaining a reader alone does not prove that the transfer completed.

### Download a version by file ID

```rust
use backblaze::Client;
use backblaze::types::FileId;

async fn download(client: &Client, id: &FileId) -> Result<(), Box<dyn std::error::Error>> {
    use backblaze::files::download::DownloadOptions;
    use tokio::io::AsyncReadExt;
    let options =
        DownloadOptions::default().with_progress(|done, total| println!("{done} / {total:?}"));
    let mut reader = client.files().download_by_id(id, options).await?;
    let mut body = Vec::new();
    reader.read_to_end(&mut body).await?;
    println!(
        "Read {} bytes; verification: {:?}",
        body.len(),
        reader.verification()
    );
    Ok(())
}
```

The example collects the full body in memory for clarity. For large files, copy or read incrementally into an appropriate destination. `DownloadOptions::with_range` requests a range; range reads can leave whole-file verification unavailable. The SDK also exposes `head_by_id` and `head_by_name` for metadata without downloading the body.

### Report upload and download progress

`UploadOptions::with_progress`, `DownloadOptions::with_progress`, and parallel download options accept callbacks receiving bytes completed and a total. The total is `Option<u64>`: `None` means unknown, and `Some(len)` is the known length (including `Some(0)` for an empty body). Treat callbacks as observations, not proof of completion: inspect the operation result and verification state. Avoid blocking a callback or placing credentials in progress logs.

## Manage files

`FileEntry` is non-exhaustive: `File(FileVersion)`, `HideMarker(VersionMarker)`, `Started(VersionMarker)`, `Folder(String)`, and `Unknown`. A `FileVersion` contains `file_name`, `content_length`, and `upload_timestamp: B2TimestampMillis`. The timestamp is milliseconds since the Unix epoch and has no `Display`; convert its `.0` with a checked integer conversion and `SystemTime::UNIX_EPOCH.checked_add(Duration::from_millis(...))`, then format using your application's time library. See the listing example in [usage_workflows.rs](../examples/usage_workflows.rs). For a readable time, `.0` is an `i64` of milliseconds: with the `chrono` crate (add it with `cargo add chrono`), `chrono::DateTime::from_timestamp_millis(file.upload_timestamp.0)` returns an `Option<DateTime<Utc>>`.


`list_names` and `list_versions` return streams; consume them and handle errors. `ListOptions` configures prefix, delimiter and page size. Folder entries are listing prefixes, not file versions. Use `info_by_id` or `info_by_name` for metadata, `hide` to create a hide marker, `reveal` to remove a current marker, and `delete_version` to delete a specific ID and name. [Files API](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/files/mod.rs)

The following stream prints visible file names and virtual folder entries. Iteration itself can fail after earlier pages were returned; handle each `Result` instead of assuming a successful initial call means all pages succeeded.

```rust
use backblaze::{Client, Error};
use backblaze::types::BucketId;

async fn list(client: &Client, bucket: &BucketId) -> Result<(), Error> {
    use backblaze::files::{FileEntry, ListOptions};
    use futures_util::StreamExt;
    let stream = client.files().list_names(
        bucket,
        ListOptions::default()
            .with_prefix("docs/")
            .with_page_size(100),
    )?;
    futures_util::pin_mut!(stream);
    while let Some(entry) = stream.next().await {
        match entry? {
            FileEntry::File(file) => {
                let time = u64::try_from(file.upload_timestamp.0).ok().and_then(|ms| {
                    std::time::UNIX_EPOCH.checked_add(std::time::Duration::from_millis(ms))
                });
                println!(
                    "{}: {} bytes, uploaded {:?}",
                    file.file_name, file.content_length, time
                );
            }
            FileEntry::Folder(name) => println!("folder: {name}"),
            _ => {}
        }
    }
    Ok(())
}
```

| Operation | Effect |
| --- | --- |
| `list_names` | Lists visible names. |
| `list_versions` | Lists versions and hide markers. |
| `info_by_id`, `info_by_name` | Retrieves metadata without downloading content. |
| `hide`, `reveal` | Creates a hide marker or removes an appropriate current marker. |
| `delete_version` | Permanently deletes the specified version, subject to lock rules. |

An unfinished large upload is not returned by `info_by_id`: the service returns not-found. Use [`FilesClient::list_unfinished_large_files`](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/files/large_upload.rs) to list unfinished uploads and [`FilesClient::cancel_large_file`](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/files/large_upload.rs) to cancel them. A delimiter folder is a listing prefix, not a stored file.

## Copy files server-side

`FilesClient::copy` copies a source file ID to a destination bucket and name. `CopyOptions` supports a range, metadata and source/destination SSE-C settings. Copy permissions and service limits apply. [Copy API](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/files/copy.rs)

```rust
use backblaze::{Client, Error};
use backblaze::types::{BucketId, FileId};

async fn copy(
    client: &Client,
    source: &FileId,
    bucket: &BucketId,
    name: &str,
) -> Result<(), Error> {
    use backblaze::files::copy::CopyOptions;
    let version = client
        .files()
        .copy(source, bucket, name, CopyOptions::default())
        .await?;
    println!("Copied version {}", version.file_id);
    Ok(())
}
```

A copy creates a new destination version. A lost response can make its outcome uncertain, so blindly retrying can create another version. Source and destination may require separate SSE-C keys; use `CopyOptions` to specify them and to choose any range or metadata replacement.

### Compose a large file from uploaded and copied parts

`FilesClient::compose` combines `ComposePart::upload` and `ComposePart::copy` parts. Configure content type, checksum, retention, legal hold or `ComposeCancellation` with `ComposeOptions`. Part ordering and B2 multipart size rules matter. [Compose API](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/files/compose.rs)

```rust
use backblaze::{Client, Error};
use backblaze::types::{BucketId, FileId};

async fn compose(
    client: &Client,
    source: FileId,
    bucket: &BucketId,
    name: &str,
) -> Result<(), Error> {
    use backblaze::files::compose::{ComposeOptions, ComposePart};
    use backblaze::files::copy::CopyRange;
    let parts = vec![
        ComposePart::copy(source.clone(), Some(CopyRange::new(0, 4_999_999)?)),
        ComposePart::copy(source, None),
    ];
    let version = client
        .files()
        .compose(bucket, name, parts, ComposeOptions::default())
        .await?;
    println!("Composed version {}", version.file_id);
    Ok(())
}
```

This example copies the first 5,000,000 bytes and then the whole source as two ordered parts; the source must be at least 5,000,000 bytes. Compositions can also mix copy and uploaded parts. Observe B2’s part size and count constraints. A `ComposeCancellation` requests cancellation, but a lost finish response can make the remote outcome uncertain. Do not assume that an error proves no version was created.

## Sync a local directory

`sync` uploads a local directory under a destination prefix. `SyncOptions` selects a comparator, concurrency, cancellation and dry-run mode. Inspect `SyncResult` for uploaded, unverified, skipped and failed paths. On failure, `SyncError::result()` retains partial results. The implementation supports Linux, macOS and Windows; other platforms return an unsupported-platform error. [Sync API and example](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/sync/mod.rs)

Call the example with `perform_sync` set to `false` and inspect the planned result; after review, call it with `true`, which plans again and then performs the sync (the example always runs the dry run first). Sync uploads under a remote prefix; it does not imply a general bidirectional mirror or automatic remote deletion. The SHA-1 comparator and metadata availability affect whether a file can safely be skipped.

In a dry run, `SyncResult::uploaded()` contains paths planned for upload and `bytes_uploaded()` is zero. `Comparator::ModTime` compares source modification times, `Size` compares lengths, `Sha1` compares whole-file SHA-1, and `None` skips names already present remotely.

```rust
use backblaze::Client;
use backblaze::types::BucketId;
use std::path::Path;

async fn plan_sync(
    client: &Client,
    bucket: &BucketId,
    root: &Path,
    perform_sync: bool,
) -> Result<(), backblaze::sync::SyncError> {
    use backblaze::sync::{Comparator, SyncOptions, sync};
    let options = SyncOptions::default()
        .with_compare(Comparator::Sha1)
        .with_dry_run(true);
    let result = sync(client, bucket, "backup/", root, options).await?;
    println!(
        "Would upload {} files; skip {}",
        result.uploaded().len(),
        result.skipped().len()
    );
    if perform_sync {
        let result = sync(
            client,
            bucket,
            "backup/",
            root,
            SyncOptions::default().with_compare(Comparator::Sha1),
        )
        .await?;
        println!("Uploaded {} files", result.uploaded().len());
    }
    Ok(())
}
```

On an error, inspect `SyncError::result()` for completed, skipped and failed paths. A cancellation request is cooperative; completed operations remain completed. Check local permissions and available bandwidth before running against a production directory.

## Manage application keys

```rust
use backblaze::{Client, Error};
use backblaze::types::BucketId;

async fn scoped_key(client: &Client, bucket: BucketId) -> Result<(), Error> {
    use backblaze::keys::CreateKeyOptions;
    use backblaze::types::Capability;
    use std::time::Duration;
    let options = CreateKeyOptions::builder(vec![Capability::ListFiles, Capability::ReadFiles])
        .with_bucket_id(bucket)
        .with_name_prefix("reports/")
        .with_lifetime(Duration::from_secs(24 * 60 * 60))
        .build()?;
    let created = client.keys().create("reports-reader", options).await?;
    // Store created.application_key securely; it is returned only at creation.
    let _secret: &str = created.application_key.expose();
    Ok(())
}
```

`KeysClient::create(&self, name: &str, options: CreateKeyOptions) -> Result<CreatedKey, Error>` takes the name first. Construct options with `backblaze::keys::CreateKeyOptions::builder(Vec<backblaze::types::Capability>)`, then `with_bucket_id`, `with_name_prefix`, `with_lifetime` and fallible `build()`. The secret is `CreatedKey::application_key`; its metadata is `CreatedKey::key`. See `scoped_key` in [usage_workflows.rs](../examples/usage_workflows.rs) for a read-only, bucket-and-prefix-scoped key with a 24-hour lifetime.


`client.keys().create`, `list` and `delete` manage keys. Build `CreateKeyOptions` with capabilities and optional bucket, prefix and lifetime restrictions. Listed `Key` values expose capabilities; a created key's secret is sensitive and is not returned by later listing. The client does not expose a general public accessor for the current session's full capability list. `allowed_bucket_ref` provides a narrower trusted bucket identity when available. [Keys](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/keys.rs) · [Client](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/client.rs)

```rust
use backblaze::{Client, Error};

async fn list_keys(client: &Client) -> Result<(), Error> {
    use futures_util::StreamExt;
    let stream = client.keys().list(None)?;
    futures_util::pin_mut!(stream);
    while let Some(key) = stream.next().await {
        let key = key?;
        println!("{}: {:?}", key.key_name, key.capabilities);
    }
    Ok(())
}
```

Creation requires key-management permissions. Select the smallest set of capabilities and restrictions needed, capture the created secret securely at creation, and revoke keys that are no longer required. Listing keys is a stream: a later page may still fail.

### Inspect capabilities before acting

The capabilities on a returned `Key` describe that key. They are not a universal preflight API for the active client; the current session does not expose a full public capability list. Handle authorization errors from actual operations and avoid inferring account-wide permissions from bucket visibility.

## Configure bucket replication

Bucket APIs include typed replication configuration, rules, source and destination types. `setup_replication` and `replication_status` provide a higher-level setup and inspection path. Suitable source and destination permissions are required. Successful configuration does not by itself prove object delivery. [Replication types](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/buckets/replication.rs) · [Helpers](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/buckets/replication_helper.rs)

Replication configuration identifies source and destination rules and may require administrative capabilities on both sides. Inspect existing settings before updating them, especially if more than one process manages rules. A successful setup reports configuration, not proof that a particular file has arrived at the destination; verify delivery separately.

For a partial update, omit a side to preserve its current settings. To remove only the source or destination, use `ReplicationConfiguration::default().clear_source()` or `.clear_destination()` with `BucketUpdate::with_replication_configuration`. The SDK reads the current configuration, retains the omitted side, and pins the update to the revision it read. This clear operation is covered by simulator tests; its wire form still needs live B2 confirmation before use.

Replication setup writes the destination first and is not atomic. If it reports a partial failure, inspect the error and retry with the same inputs. Provision replication keys and permissions separately; this example does not verify delivery.

```rust
use backblaze::{Client, Error};
use backblaze::types::BucketId;

async fn configure_replication(
    source: &Client,
    source_id: &BucketId,
    destination: &Client,
    destination_id: &BucketId,
    source_key: &str,
    destination_key: &str,
) -> Result<(), Error> {
    use backblaze::buckets::replication_helper::{ReplicationOptions, setup_replication};
    let _setup = setup_replication(
        &source.buckets(),
        source_id,
        &destination.buckets(),
        destination_id,
        source_key,
        destination_key,
        ReplicationOptions::default(),
    )
    .await?;
    Ok(())
}
```

## Encrypt files server-side

`UploadOptions::with_sse_b2()` selects SSE-B2. Omitting an upload encryption setting inherits the bucket default. Configure a bucket default with `DefaultServerSideEncryption::sse_b2()`.

For SSE-C, create a `SseCustomerKey` from 32 bytes and provide it to each upload, download or keyed HEAD operation that needs it. Preserve the original secret. Copy can use separate source and destination keys. Key IDs are caller-supplied labels, not derived from the key. [Encryption API](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/encryption.rs) · [Encryption contract](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/docs/b2-contracts.md)

### SSE-B2

SSE-B2 asks B2 to manage encryption keys. Use `UploadOptions::with_sse_b2()` for an individual upload, or configure the bucket default when appropriate. Omitting an override lets the bucket default apply.

### SSE-C

For customer-managed encryption, retain the 32-byte key securely and supply the same key when reading the object. On download use `DownloadOptions::with_sse_customer_key(SseCustomerKey::new(key))`; the upload option is named `with_customer_key`. The SDK does not store the customer’s original key for later recovery. Reading an SSE-C version without the key returns 400 `bad_request`; reading it with a different key returns 403 `access_denied`. The simulator was observed returning 403 `access_denied` for a missing key too, so do not rely on it to reproduce the live 400. The example accepts key bytes from the caller; do not substitute a hard-coded key in production.

```rust
use backblaze::{Client, Error, UploadOptions};
use backblaze::types::BucketId;

async fn encrypted_upload(
    client: &Client,
    bucket: &BucketId,
    key: [u8; 32],
) -> Result<(), Error> {
    use backblaze::encryption::SseCustomerKey;
    use bytes::Bytes;
    let options = UploadOptions::default().with_customer_key(SseCustomerKey::new(key));
    client
        .files()
        .upload(
            bucket,
            "private.txt",
            Bytes::from_static(b"private"),
            options,
        )
        .await?;
    Ok(())
}
```

Provide the same stable key ID for multipart resume when using a key ID. Losing the key makes the corresponding encrypted data inaccessible; never log it or include it in the source code.

## Apply Object Lock and legal hold

```rust
use backblaze::{Client, Error};
use backblaze::types::FileId;

async fn object_lock(client: &Client, id: &FileId, name: &str) -> Result<(), Error> {
    use backblaze::files::retention::{FileRetention, UpdateRetentionOptions};
    use backblaze::types::{LegalHold, RetentionMode};
    use std::time::{Duration, SystemTime};
    let retention = FileRetention::new(
        RetentionMode::Governance,
        SystemTime::now() + Duration::from_secs(86_400),
    );
    client
        .files()
        .update_retention(id, name, Some(retention), UpdateRetentionOptions::default())
        .await?;
    client
        .files()
        .update_legal_hold(id, name, LegalHold::On)
        .await?;
    Ok(())
}
```

Import `FileRetention` and `UpdateRetentionOptions` from `backblaze::files::retention` and `RetentionMode` and `LegalHold` from `backblaze::types`. `FileRetention::new(mode, until)` accepts a `RetentionMode` (`Governance` or `Compliance`) and a `std::time::SystemTime`. The full operation is `update_retention(&self, file_id: &FileId, file_name: &str, retention: Option<FileRetention>, options: UpdateRetentionOptions) -> Result<UpdatedRetention, Error>`. `update_legal_hold(&self, file_id: &FileId, file_name: &str, legal_hold: LegalHold) -> Result<UpdatedLegalHold, Error>` controls the separate legal hold. `CopyOptions` cannot set retention: copy first, then update the new version's retention. See the retention example in [usage_workflows.rs](../examples/usage_workflows.rs).


For an Object Lock-enabled bucket, `UploadOptions::with_retention` and `with_legal_hold` set file protection. `update_retention` and `update_legal_hold` modify an existing version when the caller has permission. Governance bypass requires the explicit `BypassGovernance` marker; compliance retention and legal holds have their own service rules. Review server policy before creating protected versions. [Retention](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/files/retention.rs) · [Legal hold](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/files/legal_hold.rs)

Object Lock requires an appropriately configured bucket and suitable application-key capabilities. Set a retention deadline and mode deliberately, and understand whether governance bypass is permitted. Legal hold and retention are separate protections; clearing one does not necessarily remove the other. Protected versions may not be deletable during example cleanup. Deleting a governance-retained version without bypass returns 401 `access_denied` with `is_lock_refusal()` true. A legal hold refuses deletion the same way even with `BypassGovernance`; clear the hold with `LegalHold::Off` first. Removing retention without bypass returns 403 `access_denied`.

To protect a copied version, enable Object Lock on the destination bucket and grant `writeFileRetentions` to the key that updates retention. The SDK rejects dates before the Unix epoch and sends representable post-epoch dates, including past dates, to B2. B2 rejects a past retain-until date with 400 `bad_request`, and setting retention on a version in a bucket without Object Lock returns 400 `bucket_missing_file_lock`. Copy returns a `FileVersion`, whose `file_id` identifies the version to update; `update_retention` returns an `UpdatedRetention` with its service-reported `retention` state.

```rust
use backblaze::{Client, Error};
use backblaze::types::{BucketId, FileId};

async fn copy_with_retention(
    client: &Client,
    source: &FileId,
    bucket: &BucketId,
    name: &str,
) -> Result<(), Error> {
    use backblaze::files::copy::CopyOptions;
    use backblaze::files::retention::{FileRetention, UpdateRetentionOptions};
    use backblaze::types::RetentionMode;
    use std::time::{Duration, SystemTime};
    let version = client
        .files()
        .copy(source, bucket, name, CopyOptions::default())
        .await?;
    let retention = FileRetention::new(
        RetentionMode::Governance,
        SystemTime::now() + Duration::from_secs(86_400),
    );
    let updated = client
        .files()
        .update_retention(
            &version.file_id,
            name,
            Some(retention),
            UpdateRetentionOptions::default(),
        )
        .await?;
    println!("Retention state: {:?}", updated.retention);
    Ok(())
}
```

## Configure event notifications

Bucket notification-rule methods read and replace rules. `update_rules` offers a read/modify/write helper; review concurrency behavior before using multiple writers. The `notifications::verify_and_parse` verifies a webhook signature over the exact raw request body before parsing. The signature header is `X-Bz-Event-Notification-Signature` and holds `v1=` followed by 64 hexadecimal characters: the HMAC-SHA256 of the raw body, keyed with the bytes of the rule's signing secret. Any other form, a wrong digest or a body over 1 MiB is rejected (`WebhookError::InvalidSignature` or `BodyTooLarge`). Limit the input body and keep the signing secret private. Parsing alone does not authenticate an event. [Bucket rules](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/buckets/notifications.rs) · [Webhook verification](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/notifications.rs)

Rules describe destination and event filtering. Replacing a rule set can overwrite concurrent changes, so coordinate writers and inspect the current configuration. Rule registration does not establish that an endpoint has received or processed an event.

### Verify incoming webhook signatures

Verify the signature against the exact raw bytes before parsing or modifying the body. Reject invalid signatures and bound the HTTP request body at your server; the helper does not replace endpoint authentication or replay policy.

```rust
fn webhook(
    request: http::Request<bytes::Bytes>,
    secret: Vec<u8>,
) -> Result<usize, backblaze::notifications::WebhookError> {
    use backblaze::notifications::{
        SIGNATURE_HEADER, WebhookError, WebhookSecret, verify_and_parse,
    };
    // The HTTP server must limit the raw body before buffering it.
    let signature = request
        .headers()
        .get(SIGNATURE_HEADER)
        .and_then(|value| value.to_str().ok())
        .ok_or(WebhookError::InvalidSignature)?;
    let events = verify_and_parse(request.body(), signature, &WebhookSecret::new(secret))?;
    Ok(events.len())
}
```

## Share files with a download authorization

```rust
use backblaze::Client;

async fn authorized_url(
    client: &Client,
    bucket_name: &str,
    name: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::time::Duration;
    let bucket = client.buckets().get(bucket_name).await?;
    let reference = bucket
        .bucket_ref()
        .ok_or("missing trusted bucket identity")?;
    let url = client
        .urls()
        .auth_url(&reference, name, Duration::from_secs(3600), None)
        .await?;
    // Deliver this bearer URL securely to the intended recipient.
    let _url_string: &str = url.expose();
    Ok(())
}
```

`UrlClient::auth_url(&self, bucket: &BucketRef, name: &str, ttl: Duration, disposition: Option<&str>) -> Result<AuthorizedUrl, Error>` accepts an optional content-disposition value as its fourth argument. Obtain a `BucketRef` from `Bucket::bucket_ref()` or `Client::allowed_bucket_ref()` when available; it combines an ID and a name and is not constructed from unchecked strings. The lifetime must be zero or at least one second and less than 1000 days. `auth_token` returns `DownloadToken`, while `auth_url` returns `AuthorizedUrl`; both wrap bearer secrets. Use `url.expose()` to obtain the URL string, and `token.expose()` for the token; share these only with the intended recipient. See the authorized URL example in [usage_workflows.rs](../examples/usage_workflows.rs).


`client.urls().auth_token` obtains a prefix-scoped download token, and `auth_url` builds an authorized URL. `DownloadToken` and `AuthorizedUrl` wrap secrets; expose them only at the request boundary and do not log them. These are Native API URLs, not S3 presigned URLs. [URL API](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/urls.rs)

The token is a bearer credential for the selected prefix and lifetime. Share it only over a secure channel with the intended recipient, and avoid printing either the token or an authorized URL.

```rust
use backblaze::{Client, Error};
use backblaze::types::BucketId;

async fn token(client: &Client, bucket: &BucketId) -> Result<(), Error> {
    use std::time::Duration;
    let token = client
        .urls()
        .auth_token(bucket, "public/", Duration::from_secs(3600))
        .await?;
    // Send token.expose() only to the intended recipient over a secure channel.
    let _token_string: &str = token.expose();
    Ok(())
}
```

## Persist authorization across restarts

```rust
use backblaze::Client;

fn persistence_warnings(client: &Client) {
    let warnings = client.take_persistence_warnings();
    for warning in warnings.warnings {
        eprintln!("Persistence warning: {warning:?}");
    }
    if warnings.dropped > 0 {
        eprintln!("Additional warnings: {}", warnings.dropped);
    }
}
```

`Client::take_persistence_warnings()` returns `backblaze::PersistenceWarnings`, containing `warnings: Vec<PersistenceWarning>` and `dropped: u64` for warnings lost to the bounded buffer. Inspect both; see `persistence_warnings` in [usage_workflows.rs](../examples/usage_workflows.rs).


Pass an `Arc<FileSessionStore>` to `ClientOptions::with_session_store` to persist authorization data. The client validates cached sessions and can reauthorize when appropriate. Treat the store as sensitive credential material and protect its path. Check `Client::take_persistence_warnings` for persistence failures after initialization. On Unix, an existing parent directory of the store must grant no group or other access; otherwise `Client::new` fails with `ErrorKind::SessionStore` rather than reporting a warning. A missing parent is created with mode 0700 and the session file with mode 0600. [Session stores](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/auth/store.rs)

```rust
use backblaze::{Client, Error};
use std::path::Path;

async fn session(id: String, key: String, path: &Path) -> Result<Client, Error> {
    use backblaze::{ClientOptions, FileSessionStore};
    use std::sync::Arc;
    let options =
        ClientOptions::new().with_session_store(Arc::new(FileSessionStore::new(path)));
    Client::new(id, key, options).await
}
```

The store contains sensitive session data. Choose a protected path, manage its lifecycle, and inspect persistence warnings rather than assuming that a successful authorization also persisted successfully. Session persistence is an optimization; applications must still handle authorization failures.

## Import only the packages you need

Import `Client` and `ClientOptions` from `backblaze`; feature-specific types live in modules such as `backblaze::files`, `backblaze::keys` and `backblaze::notifications`. The default feature supplies the HTTP backend. Disable default features only when providing a suitable `HttpTransport`; enable `simulator` separately for the in-crate test backend.

The SDK has modules under one crate, with data-plane modules and associated wire types gated together by `unstable-data-plane`. `http` is enabled by default; disabling it makes the application responsible for supplying a transport. Cargo features are additive across the dependency graph.

## Use S3-compatible tooling

This SDK speaks the B2 Native API. Applications that need AWS SDK interfaces or S3 Signature Version 4 should use an S3-compatible client configured for B2's S3 endpoint. This crate does not expose an S3 client or S3 presigned-URL API.

Use the B2 S3 endpoint and credentials with an AWS-compatible SDK or tool for S3 workflows. The Rust SDK’s Native API URLs and bearer download tokens are not interchangeable with S3 presigned URLs.

## Configure reliability and security

The client applies retry and authorization-refresh behavior. Upload and multipart-finish retries have operation-specific rules; check the final result. `ClientOptions::with_transport` injects an `HttpTransport`, and `with_user_agent_suffix` appends an application identifier. `with_danger_accept_any_host` is intended for the simulator and must not be used for production endpoints. Avoid logging tokens, authorized URLs, keys or untrusted response bodies. [Transport](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/transport/mod.rs) · [Retry](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/retry/mod.rs)

### Retry behavior

Retries are operation-specific. A retryable error does not prove that an earlier request had no effect: a lost response after a mutating operation can leave an unknown outcome. Consult the operation’s contract and reconcile state before repeating non-idempotent work.

For an idempotent read, an application can apply a bounded retry after SDK retries are exhausted. Honor `retry_after()` when present. Mutations may have succeeded despite a lost response; reconcile their outcome before retrying.

```rust
use backblaze::{Client, Error};

async fn retry_bucket_lookup(client: &Client, name: &str) -> Result<(), Error> {
    use std::time::Duration;
    for attempt in 0..3 {
        match client.buckets().get(name).await {
            Ok(bucket) => {
                println!("{}", bucket.bucket_id);
                return Ok(());
            }
            Err(error) if error.is_retryable() && attempt < 2 => {
                tokio::time::sleep(error.retry_after().unwrap_or(Duration::from_secs(1))).await;
            }
            Err(error) => return Err(error),
        }
    }
    unreachable!()
}
```

### Identify your traffic and supply a custom transport

`ClientOptions::with_user_agent_suffix` accepts `impl Into<String>` (for example, `"my-app/1.0"`) and appends it to the header as `b2-sdk/<version> (rust/<rustc>; <os>/<arch>) my-app/1.0`. `with_api_base` also accepts `impl Into<String>`; the simulator example below passes `"http://b2sim.invalid"`. `ClientOptions::with_transport` accepts an `Arc<dyn HttpTransport>`. Custom transports are responsible for honoring the trait’s streaming and error contracts. Host validation is a security boundary; do not opt into `with_danger_accept_any_host` for production.

```rust
fn client_options() -> backblaze::ClientOptions {
    backblaze::ClientOptions::new()
        .with_api_base("https://api.backblazeb2.com")
        .with_user_agent_suffix("my-app/1.0")
}
```

### Troubleshoot with verbose logging

Enable the default `logging` feature and add `tracing-subscriber = { version = "0.3", features = ["env-filter"] }` to your application. Set `RUST_LOG=backblaze=debug`, then install a subscriber before any SDK call:

```rust
use tracing_subscriber::EnvFilter;

tracing_subscriber::fmt()
    .with_env_filter(EnvFilter::from_default_env())
    .init();
```

For `default-features = false`, explicitly enable `logging`. The SDK emits structured request and retry events without credentials, authorization headers, SSE-C keys, or request/response bodies. The application controls filtering and output through its subscriber.

## Handle errors

```rust
use backblaze::Error;

fn classify_error(error: &Error) {
    use backblaze::ErrorKind;
    match error.kind() {
        _ if error.is_retryable() => eprintln!("Retryable failure after SDK retries"),
        ErrorKind::Api if error.is_not_found() => eprintln!("Object not found"),
        ErrorKind::Api => {
            eprintln!("B2 status {:?}, code {:?}", error.status(), error.b2_code())
        }
        _ => eprintln!("Operation failed: {error}"),
    }
}
```

`ErrorKind` is non-exhaustive: match the cases your application understands and keep a fallback. Its variants include `Api`, `Transport`, `Timeout`, `RefreshStalled`, `ChecksumMismatch`, `InvalidUrlHost`, `InvalidConfig`, `SessionStore`, `ReplicationUnreadable`, `ReplicationPartial`, `ObjectLockUnreadable`, `Serialization`, `StreamIo`, `NonReplayableUpload`, `Unsupported`, `Cancelled`, and `PartialFailure`. API errors may carry an HTTP status and B2 code; local and transport errors may not. A key that lacks a capability, or acts outside its bucket or name prefix, receives 401 `unauthorized`, as does a wrong application key at authorization. `access_denied` comes from refusals such as Object Lock (401, with `is_lock_refusal()` true), a wrong SSE-C key (403) or a retention change that needs governance bypass (403). A 404 is classified as not found, as is 400 `file_not_present`; inspect both `status()` and `b2_code()` rather than treating every denial as missing. The SDK already retries eligible transient transport failures, throttling and server errors according to its retry policy, and handles authorization refresh; a final retryable error still needs operation-specific idempotency and outcome checks before an application retries. See the error example in [usage_workflows.rs](../examples/usage_workflows.rs). There is no `is_permission_denied` helper: treat 401 `unauthorized` as missing permission or bad credentials, check `is_lock_refusal()` before treating `access_denied` as a permission problem, and keep both separate from `is_not_found`. A complete match order is `is_retryable`, then `is_not_found`, then `is_lock_refusal`, then status 401 for missing permission, then the general `Api` arm. `is_retryable` is true for transport and timeout errors and for HTTP 408, 429, 500, 502, 503 and 504; a 401 is handled by the SDK's authorization refresh and is not reported as retryable. Check `is_retryable` before the general `ErrorKind::Api` arm, as in the example, or retryable API errors such as 429 and 503 will never reach it.


`Error::kind`, `status`, `b2_code`, `is_not_found`, `is_conflict`, `is_retryable` and `is_lock_refusal` provide structured information. A retryable classification is not permission to blindly repeat every operation: consider idempotency and unknown outcomes. Check `orphaned_file_id` when multipart cleanup reports an unfinished upload and pass the ID to [`FilesClient::cancel_large_file`](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/files/large_upload.rs). [Error API](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/error.rs)

Use structured methods rather than matching human-readable text. `is_not_found` can support a missing-object branch; `is_lock_refusal` can distinguish a lock-related refusal. Status and B2 code may be absent for local or transport errors. Keep the error available for diagnosis while avoiding disclosure of secret-bearing application data.

## Test without a network

The complete test module below comes from the compiled companion example. For an application, add `backblaze = { version = "=0.1.2", features = ["simulator", "unstable-data-plane"] }` under `[dev-dependencies]`, along with `bytes` and Tokio test/runtime features.

```rust
mod simulator_example {
    use backblaze::files::download::DownloadOptions;
    use backblaze::transport::Simulator;
    use backblaze::{Client, ClientOptions, UploadOptions};
    use bytes::Bytes;
    use std::sync::Arc;
    use tokio::io::AsyncReadExt;

    #[tokio::test]
    async fn offline_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
        let simulator = Simulator::new();
        let bucket = simulator.seed("example-bucket");
        let options = ClientOptions::new()
            .with_api_base("http://b2sim.invalid")
            .with_danger_accept_any_host()
            .with_transport(Arc::new(simulator));
        let client = Client::new("id", "key", options).await?;
        let uploaded = client
            .files()
            .upload(
                &bucket,
                "hello.txt",
                Bytes::from_static(b"hello"),
                UploadOptions::default(),
            )
            .await?;
        let mut reader = client
            .files()
            .download_by_id(&uploaded.version().file_id, DownloadOptions::default())
            .await?;
        let mut content = Vec::new();
        reader.read_to_end(&mut content).await?;
        assert_eq!(content, b"hello");
        Ok(())
    }
}
```

For an application test, enable `simulator` and `unstable-data-plane` in your Cargo dev-dependency, as above. Construct `Simulator::new()`, seed a bucket, and inject it with `ClientOptions::with_transport` and the controlled simulator host override. Run your application tests with `cargo test`. The simulator can record calls and script failures, but models only a subset of B2 and does not establish live permissions, billing, delivery or exact service fidelity. Never enable the host override for production.

Contributor note: in this SDK checkout, run `cargo test --example usage_workflows --features simulator,unstable-data-plane` to run the checked-in example.

## Live verification

On December 16, 2026, the workflows in this guide ran against a dedicated test account using backblaze 0.1.2 from the `main` branch, with disposable buckets that were deleted afterwards. These ran live: first transfer; multipart upload with part size and concurrency; resume after the uploading process was killed (the SDK reused the unfinished upload); stream upload; download by name and by ID with progress totals; range download; listing with timestamps and folders; server-side copy; compose; sync dry run, real run and no-op rerun; a scoped read-only key (reads under its prefix, refused writes and out-of-prefix access); authorized URL and download token fetched with a plain HTTP client; SSE-B2 and SSE-C; Object Lock retention and legal hold, including refused deletion and governance bypass; copy then retention; session persistence across two processes; error classification for missing files, missing buckets and a wrong key; and the application retry loop. Not run live: replication setup and delivery, webhook delivery, notification rules, CORS and lifecycle rules, and inspection of the sent user-agent header. Statuses quoted in this guide are those observed in that run; B2 can change service behavior.

## Runtime support

The crate requires Rust **1.88** and uses Tokio and edition 2024. The [CI workflow](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/.github/workflows/ci.yml) tests these combinations:

| Platform | CI checks |
| --- | --- |
| Ubuntu | Default and all-feature tests; all-feature clippy and docs; no-default-feature tests and data-plane clippy; Rust 1.88 all-feature check. |
| macOS | Default and all-feature tests; all-feature clippy and docs. |
| Windows | Default and all-feature tests; all-feature clippy and docs. |

Directory sync supports Linux, macOS and Windows; other platforms return an unsupported-platform error.

## Upgrading and breaking changes

The SDK is pre-1.0 and enables the data plane by default. Pin an exact revision or release, review the [changelog](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/CHANGELOG.md), and compile and run your tests before upgrading. Revisit retry, data protection and permissions assumptions when changing revisions; API compatibility alone does not verify live service behavior.

## Capabilities reference

These 17 areas cover the public surface described here. Data-plane APIs use the default-enabled `unstable-data-plane` feature; examples refer to the sections above or [usage_workflows.rs](../examples/usage_workflows.rs). API details are pinned to [v0.1.2 source](https://github.com/Backblaze/b2-sdk-rust/tree/v0.1.2/src).

| Area | Entry point | Signature or key types | Availability | Example |
| --- | --- | --- | --- | --- |
| Client/auth | `Client::new` | `ClientOptions`, `FileSessionStore` | Default | First transfer; session |
| Buckets | `client.buckets()` | `BucketsClient`, `BucketId` | Default | Buckets |
| Objects | `list_names`, `list_versions`, `delete_version` | `FileEntry`, `ListOptions`, `FileId` | Default | Listing |
| Upload | `upload` | `UploadBody`, `UploadOptions`, `UploadResult` | Default | Upload |
| Download | `download_content`, `download_by_id` | `BucketName`, `DownloadOptions`, `DownloadReader` | Default | Download |
| Keys | `keys().create` | `CreateKeyOptions`, `Capability`, `CreatedKey` | Default | Scoped key |
| Private downloads | `urls().auth_url` | `BucketRef`, `AuthorizedUrl`, `DownloadToken` | Default | Authorized URL |
| Copy/compose | `copy`, `compose` | `CopyOptions`, `ComposePart`, `ComposeOptions` | Default | Copy; compose |
| Replication | `setup_replication`, `replication_status` | `ReplicationConfiguration` | Default | Replication reference |
| Sync | `sync` | `SyncOptions`, `Comparator`, `SyncResult` | Default | Dry run |
| Encryption | `UploadOptions::with_customer_key` | `SseCustomerKey` | Default | SSE-C upload |
| Object Lock | `update_retention`, `update_legal_hold` | `FileRetention`, `UpdateRetentionOptions`, `LegalHold` | Default | Retention |
| Notifications | `verify_and_parse` | `WebhookSecret` | Default | Webhook |
| Progress | `DownloadOptions::with_progress` | Callback receives completed bytes and `Option<u64>` total | Default | Download |
| Errors/retries | `Error::kind`, `Error::is_retryable` | `ErrorKind`, `Error` | Default | Error handling |
| Transport/testing | `ClientOptions::with_transport` | `HttpTransport`, `DefaultHttpTransport`, `Simulator` | Default transport seam; simulator feature | Offline test |
| Low-level | `Client::post_json` | Typed JSON request and response | Default | Source reference |

### Type cheat sheet

| Type and import | Meaning |
| --- | --- |
| `backblaze::types::BucketId` | Service-assigned bucket identifier, used for writes and listing. |
| `backblaze::types::BucketName` | Validated bucket name, used for downloads by name. |
| `backblaze::types::BucketRef` | Trusted bucket ID/name pair for URL operations. |
| `backblaze::types::FileId` | Identifier of one file version or unfinished upload. |
| `backblaze::UploadBody` | Input accepted by upload, including replayable and single-pass sources. |
| `backblaze::UploadResult` | Uploaded version plus whole-file verification status. |
| `backblaze::sync::Comparator` | Policy used to compare local and remote files for sync. |
| `backblaze::notifications::WebhookSecret` | Secret used to verify incoming webhook signatures. |
| `backblaze::urls::DownloadToken` | Secret bearer credential for authorized private downloads. |
| `backblaze::files::compose::ComposeCancellation` | Cloneable handle to request cancellation of a compose operation. |
| `backblaze::PersistenceWarning` | A session persistence operation and its error; inspect warnings even after authorization succeeds. |
| `backblaze::transport::HttpTransport` | Trait implemented by HTTP backends that send SDK requests and return responses. |
| `backblaze::files::delete::BypassGovernance` | Explicit marker for requesting governance bypass on deletion. |

## Learn more

- [SDK README](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/README.md), [source](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/src/lib.rs), and [changelog](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/CHANGELOG.md).
- [B2 contracts and recorded service behavior](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/docs/b2-contracts.md).
- [Testing guide](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/docs/testing.md) and [product specifications](https://github.com/Backblaze/b2-sdk-rust/blob/v0.1.2/docs/product-specs/README.md).
- [B2 Native API documentation](https://www.backblaze.com/apidocs/introduction-to-the-b2-native-api).
- [B2 S3 Compatible API](https://www.backblaze.com/docs/cloud-storage-s3-compatible-api).
