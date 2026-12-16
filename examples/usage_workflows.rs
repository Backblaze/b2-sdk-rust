//! Compiled companion functions for the usage guide; these are not run by `main`.
#![allow(dead_code)]

#[cfg(feature = "unstable-data-plane")]
mod workflows {
    use backblaze::types::{BucketId, FileId};
    use backblaze::{Client, Error, UploadFile, UploadOptions};
    use std::path::Path;

    mod first_transfer {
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
    }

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
        let _version_id = &result.version().file_id;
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
    // END webhook

    // BEGIN token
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

    // BEGIN client_options
    fn client_options() -> backblaze::ClientOptions {
        backblaze::ClientOptions::new()
            .with_api_base("https://api.backblazeb2.com")
            .with_user_agent_suffix("my-app/1.0")
    }
    // END client_options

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
        let _secret: &str = created.application_key.expose();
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
        let _url_string: &str = url.expose();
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

    // BEGIN copy_with_retention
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
    // END copy_with_retention

    // BEGIN replication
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
    // END replication

    // BEGIN retry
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
    // END retry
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
