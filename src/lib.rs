//! A Rust client for the Backblaze B2 Native API.
//!
//! Use [`Client`] to authorize an application key and work with buckets. File operations,
//! application-key management, sync, encryption, notifications, and download URLs are available
//! through the optional `unstable-data-plane` feature. The client uses Tokio for asynchronous I/O.
//!
//! # Quick start
//!
//! Add `backblaze = "0.1.2"` and Tokio with the `macros` and `rt-multi-thread` features to your
//! dependencies. Create a B2 application key with permission to list the bucket, and set
//! `B2_APPLICATION_KEY_ID` and `B2_APPLICATION_KEY` in your environment.
//!
//! ```no_run
//! use backblaze::{Client, ClientOptions};
//!
//! #[tokio::main]
//! async fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let id = std::env::var("B2_APPLICATION_KEY_ID")?;
//!     let key = std::env::var("B2_APPLICATION_KEY")?;
//!     let client = Client::new(id, key, ClientOptions::new()).await?;
//!     let bucket = client.buckets().get("my-bucket").await?;
//!     println!("Bucket: {}", bucket.bucket_name);
//!     Ok(())
//! }
//! ```
//!
//! # Handling errors
//!
//! Operations return [`Error`], which exposes structured classification and service details.
//! Consider whether an operation is safe to repeat before retrying an error yourself.
//!
//! ```no_run
//! # use backblaze::{Client, Error};
//! # async fn example(client: &Client) -> Result<(), Error> {
//! match client.buckets().get("my-bucket").await {
//!     Ok(bucket) => println!("Found {}", bucket.bucket_name),
//!     Err(error) if error.is_not_found() => eprintln!("Bucket not found"),
//!     Err(error) => return Err(error),
//! }
//! # Ok(())
//! # }
//! ```
//!
//! # Cargo features
//!
//! | Feature | Default | Purpose |
//! | --- | --- | --- |
//! | `reqwest-backend` | Yes | HTTP transport; disable to provide a custom [`transport::HttpTransport`]. |
//! | `logging` | Yes | Structured request and retry events through `tracing`. |
//! | `unstable-data-plane` | No | Preview file operations and associated APIs. |
//! | `simulator` | No | In-process transport for offline testing. |
//!
//! # Logging
//!
//! The default `logging` feature emits structured events under `backblaze::http`. Add
//! `tracing-subscriber = { version = "0.3", features = ["env-filter"] }` to your application,
//! set `RUST_LOG=backblaze=debug`, and install a subscriber before calling the SDK. If you use
//! `default-features = false`, enable `logging` explicitly to receive these events.
//!
//! ```no_run
//! use tracing_subscriber::EnvFilter;
//!
//! fn main() {
//!     tracing_subscriber::fmt()
//!         .with_env_filter(EnvFilter::from_default_env())
//!         .init();
//!     // Create and use a backblaze::Client after installing the subscriber.
//! }
//! ```
//!
//! Events contain operational identifiers, status and retry metadata, and byte counts.
//! They never include request or response bodies, credentials, authorization headers, or SSE-C keys.
//!
//! # Rust version and stability
//!
//! The minimum supported Rust version is **1.88**. This crate is pre-1.0; review release notes
//! and test your application before upgrading. APIs behind `unstable-data-plane` are preview and
//! outside the stability guarantees of the rest of the crate.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(all(doctest, feature = "reqwest-backend", feature = "unstable-data-plane"))]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

#[cfg(test)]
extern crate self as backblaze;

pub mod auth;
pub mod buckets;
pub mod client;
pub mod codec;
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
#[cfg(feature = "unstable-data-plane")]
pub mod encryption;
pub mod error;
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
#[cfg(feature = "unstable-data-plane")]
pub mod files;
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
#[cfg(feature = "unstable-data-plane")]
pub mod keys;
#[cfg(feature = "unstable-data-plane")]
mod listing;
#[cfg(feature = "logging")]
mod log;
/// Inbound event notification verification and parsing (preview).
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
#[cfg(feature = "unstable-data-plane")]
pub mod notifications;
#[cfg(feature = "unstable-data-plane")]
mod progress;
pub mod retry;
pub mod secret;
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
#[cfg(feature = "unstable-data-plane")]
pub mod sync;
pub mod transport;
pub mod types;
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
#[cfg(feature = "unstable-data-plane")]
pub mod urls;

pub use auth::FileSessionStore;
pub use client::{
    Client, ClientOptions, PersistenceOperation, PersistenceWarning, PersistenceWarnings,
};
pub use error::{Error, ErrorKind};
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
#[cfg(feature = "unstable-data-plane")]
pub use files::upload::{
    UploadBody, UploadFile, UploadOptions, UploadResult, UploadStream, UploadVerification,
};
pub use secret::Secret;
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
#[cfg(feature = "unstable-data-plane")]
pub use sync::{
    Comparator, SyncCancellation, SyncError, SyncFileFailure, SyncOptions, SyncResult, sync,
};
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
#[cfg(feature = "unstable-data-plane")]
pub use urls::{AuthorizedUrl, DownloadToken, UrlClient};
