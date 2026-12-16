//! Compiled companion functions for the usage guide; these are not run by `main`.
#![allow(dead_code)]

#[cfg(feature = "unstable-data-plane")]
mod workflows {
    use backblaze::types::{BucketId, FileId};
    use backblaze::{Client, Error, UploadFile, UploadOptions};
    use std::path::Path;

    // BEGIN buckets
    async fn buckets(client: &Client, name: &str) -> Result<(), Error> {
        let bucket = client.buckets().get(name).await?;
        println!("Bucket {}: {}", bucket.bucket_name, bucket.bucket_id);
        Ok(())
    }
    // END buckets

    // BEGIN upload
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
        println!(
            "Whole-file verification: {:?}",
            result.whole_file_verification()
        );
        Ok(())
    }
    // END upload

    // BEGIN download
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
    // END download

    // BEGIN listing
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
    // END listing

    // BEGIN copy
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
    // END copy

    // BEGIN compose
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
    // END compose

    // BEGIN sync
    async fn plan_sync(
        client: &Client,
        bucket: &BucketId,
        root: &Path,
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
        Ok(())
    }
    // END sync

    // BEGIN keys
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
    // END keys

    // BEGIN encryption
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
    // END encryption

    // BEGIN webhook
    fn webhook(
        body: &[u8],
        signature: &str,
        secret: Vec<u8>,
    ) -> Result<usize, backblaze::notifications::WebhookError> {
        use backblaze::notifications::{WebhookSecret, verify_and_parse};
        let events = verify_and_parse(body, signature, &WebhookSecret::new(secret))?;
        Ok(events.len())
    }
    // END webhook

    // BEGIN token
    async fn token(client: &Client, bucket: &BucketId) -> Result<(), Error> {
        use std::time::Duration;
        let token = client
            .urls()
            .auth_token(bucket, "public/", Duration::from_secs(3600))
            .await?;
        // Send token.expose() only to the intended recipient over a secure channel.
        let _ = token;
        Ok(())
    }
    // END token

    // BEGIN session
    async fn session(id: String, key: String, path: &Path) -> Result<Client, Error> {
        use backblaze::{ClientOptions, FileSessionStore};
        use std::sync::Arc;
        let options =
            ClientOptions::new().with_session_store(Arc::new(FileSessionStore::new(path)));
        Client::new(id, key, options).await
    }
    // END session

    // BEGIN scoped_key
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
        let _ = created;
        Ok(())
    }
    // END scoped_key

    // BEGIN download_name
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
    // END download_name

    // BEGIN warnings
    fn persistence_warnings(client: &Client) {
        let warnings = client.take_persistence_warnings();
        for warning in warnings.warnings {
            eprintln!("Persistence warning: {warning:?}");
        }
        if warnings.dropped > 0 {
            eprintln!("Additional warnings: {}", warnings.dropped);
        }
    }
    // END warnings

    // BEGIN object_lock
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
    // END object_lock

    // BEGIN authorized_url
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
        let _ = url;
        Ok(())
    }
    // END authorized_url

    // BEGIN classify_error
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
    // END classify_error
}

fn main() {
    println!("Companion functions compile; see docs/usage-guide.md before using them.");
}

#[cfg(all(test, feature = "simulator", feature = "unstable-data-plane"))]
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
