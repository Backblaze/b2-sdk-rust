//! Bucket creation, listing, retrieval, updates, and deletion.
//!
//! [`BucketsClient`] shares authorization and retry handling with its [`Client`]. For updates,
//! `None` preserves a setting and `Some(empty)` clears it.

/// Default Object Lock retention settings.
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
#[cfg(feature = "unstable-data-plane")]
pub mod default_lock;

/// Typed CORS rules.
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
#[cfg(feature = "unstable-data-plane")]
pub mod cors;

/// Bucket notification rules.
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
#[cfg(feature = "unstable-data-plane")]
pub mod notifications;

/// Typed replication configuration.
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
#[cfg(feature = "unstable-data-plane")]
pub mod replication;

/// Merge-safe replication setup helpers.
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
#[cfg(feature = "unstable-data-plane")]
pub mod replication_helper;

/// Typed lifecycle rules.
#[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
#[cfg(feature = "unstable-data-plane")]
pub mod lifecycle;

use crate::client::Client;
use crate::error::Error;
use crate::types::bucket::ListBucketsResponse;
use crate::types::{AccountId, BucketId, BucketType};
use bytes::Bytes;
use serde::Serialize;
use serde::de::DeserializeOwned;
#[cfg(feature = "unstable-data-plane")]
use serde_json::Value;
use std::collections::BTreeMap;

pub use crate::types::bucket::Bucket;

/// Parameters for [`BucketsClient::create`]. Unset optional fields are omitted from the request.
/// Create with `BucketCreate::default()`, then assign the desired public fields.
///
/// ```
/// use backblaze::buckets::BucketCreate;
/// let mut create = BucketCreate::default();
/// create.bucket_type = Some(backblaze::types::BucketType::AllPublic);
/// ```
///
/// ```compile_fail
/// use backblaze::buckets::BucketCreate;
/// let _ = BucketCreate { ..Default::default() };
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct BucketCreate {
    /// Visibility; `None` sends `allPrivate`.
    pub bucket_type: Option<BucketType>,
    /// Caller-defined bucket info.
    pub bucket_info: Option<BTreeMap<String, String>>,
    /// Lifecycle rules.
    #[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
    #[cfg(feature = "unstable-data-plane")]
    pub lifecycle_rules: Option<lifecycle::LifecycleRules>,
    /// CORS rules.
    #[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
    #[cfg(feature = "unstable-data-plane")]
    pub cors_rules: Option<Vec<cors::CorsRule>>,
    /// Whether to enable Object Lock on the new bucket. False is omitted, not a disable request.
    #[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
    #[cfg(feature = "unstable-data-plane")]
    pub file_lock_enabled: Option<bool>,
    /// Default server-side encryption, when explicitly set.
    pub default_server_side_encryption: Option<crate::types::DefaultServerSideEncryption>,
    /// Replication settings.
    #[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
    #[cfg(feature = "unstable-data-plane")]
    pub replication_configuration: Option<replication::ReplicationConfiguration>,
}

/// ```compile_fail
/// use backblaze::buckets::BucketUpdate;
/// let _ = BucketUpdate { ..Default::default() };
/// ```
/// Parameters for [`BucketsClient::update`]. `None` keeps the stored value; `Some(empty)` clears
/// `bucket_info`, `cors_rules` or `lifecycle_rules`.
/// Create with `BucketUpdate::default()`, then assign the desired public fields.
///
/// ```
/// use backblaze::buckets::BucketUpdate;
/// let mut update = BucketUpdate::default();
/// update.if_revision_is = Some(1);
/// assert_eq!(update.if_revision_is, Some(1));
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct BucketUpdate {
    /// New visibility type.
    pub bucket_type: Option<BucketType>,
    /// Replacement bucket info; an empty map clears it.
    pub bucket_info: Option<BTreeMap<String, String>>,
    /// Replacement CORS rules; an empty list clears them.
    #[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
    #[cfg(feature = "unstable-data-plane")]
    pub cors_rules: Option<Vec<cors::CorsRule>>,
    /// Replacement lifecycle rules; an empty list clears them.
    #[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
    #[cfg(feature = "unstable-data-plane")]
    pub lifecycle_rules: Option<lifecycle::LifecycleRules>,
    /// Replication settings; omitted leaves the current configuration unchanged.
    #[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
    #[cfg(feature = "unstable-data-plane")]
    pub replication_configuration: Option<replication::ReplicationConfiguration>,
    /// Request Object Lock enablement; false is omitted and cannot disable Object Lock.
    /// Enabling reads the bucket first and requires `listBuckets` and `readBucketRetentions`.
    /// If `ifRevisionIs` was not supplied, the SDK pins the observed revision, so a concurrent
    /// update can cause a conflict instead of last-writer-wins.
    #[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
    #[cfg(feature = "unstable-data-plane")]
    pub file_lock_enabled: Option<bool>,
    /// Keep, set or clear the bucket's default retention.
    #[cfg_attr(docsrs, doc(cfg(feature = "unstable-data-plane")))]
    #[cfg(feature = "unstable-data-plane")]
    pub default_retention: default_lock::RetentionUpdate,
    /// Set the bucket's default server-side encryption; omission preserves it.
    pub default_server_side_encryption: Option<crate::types::DefaultServerSideEncryption>,
    /// Optimistic lock: the update fails with a conflict unless the bucket is at this revision.
    /// Pass `bucket.revision` to require the current revision.
    pub if_revision_is: Option<i64>,
}

/// Optional filters for [`BucketsClient::list`].
#[derive(Debug, Clone, Default)]
pub struct BucketFilter {
    /// Match one bucket ID.
    pub bucket_id: Option<BucketId>,
    /// Match one exact bucket name.
    pub bucket_name: Option<String>,
    /// Match any of these types.
    pub bucket_types: Option<Vec<BucketType>>,
}

/// The result of [`BucketsClient::create`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct CreatedBucket {
    /// The created, or already existing, bucket.
    pub bucket: Bucket,
    /// `true` when a same-name bucket already existed: nothing was created and none of the
    /// attributes passed were applied.
    pub existed: bool,
}

/// Bucket operations over a shared [`Client`].
#[derive(Debug, Clone)]
pub struct BucketsClient {
    client: Client,
}

#[cfg(feature = "unstable-data-plane")]
fn file_lock_not_enabled(value: &Option<bool>) -> bool {
    *value != Some(true)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CreateRequest {
    bucket_type: BucketType,
    #[serde(skip_serializing_if = "Option::is_none")]
    bucket_info: Option<BTreeMap<String, String>>,
    #[cfg(feature = "unstable-data-plane")]
    #[serde(skip_serializing_if = "Option::is_none")]
    lifecycle_rules: Option<Vec<Value>>,
    #[cfg(feature = "unstable-data-plane")]
    #[serde(skip_serializing_if = "Option::is_none")]
    cors_rules: Option<Vec<Value>>,
    #[cfg(feature = "unstable-data-plane")]
    #[serde(skip_serializing_if = "file_lock_not_enabled")]
    file_lock_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    default_server_side_encryption: Option<crate::types::DefaultServerSideEncryption>,
    #[cfg(feature = "unstable-data-plane")]
    #[serde(skip_serializing_if = "Option::is_none")]
    replication_configuration: Option<Value>,
}

impl CreateRequest {
    fn from_params(params: BucketCreate) -> Result<Self, Error> {
        Ok(Self {
            bucket_type: params.bucket_type.unwrap_or(BucketType::AllPrivate),
            bucket_info: params.bucket_info,
            #[cfg(feature = "unstable-data-plane")]
            cors_rules: params.cors_rules.map(cors::encode_rules).transpose()?,
            #[cfg(feature = "unstable-data-plane")]
            lifecycle_rules: params
                .lifecycle_rules
                .map(lifecycle::LifecycleRules::encode)
                .transpose()?,
            #[cfg(feature = "unstable-data-plane")]
            replication_configuration: params
                .replication_configuration
                .map(replication::encode_configuration)
                .transpose()?,
            #[cfg(feature = "unstable-data-plane")]
            file_lock_enabled: params.file_lock_enabled,
            default_server_side_encryption: params.default_server_side_encryption,
        })
    }
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct UpdateRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    bucket_type: Option<BucketType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bucket_info: Option<BTreeMap<String, String>>,
    #[cfg(feature = "unstable-data-plane")]
    #[serde(skip_serializing_if = "Option::is_none")]
    cors_rules: Option<Vec<Value>>,
    #[cfg(feature = "unstable-data-plane")]
    #[serde(skip_serializing_if = "Option::is_none")]
    lifecycle_rules: Option<Vec<Value>>,
    #[cfg(feature = "unstable-data-plane")]
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg(feature = "unstable-data-plane")]
    replication_configuration: Option<Value>,
    #[cfg(feature = "unstable-data-plane")]
    #[serde(skip_serializing_if = "file_lock_not_enabled")]
    file_lock_enabled: Option<bool>,
    #[cfg(feature = "unstable-data-plane")]
    #[serde(
        skip_serializing_if = "default_lock::RetentionUpdate::is_keep",
        serialize_with = "default_lock::serialize_update"
    )]
    default_retention: default_lock::RetentionUpdate,
    #[serde(skip_serializing_if = "Option::is_none")]
    default_server_side_encryption: Option<crate::types::DefaultServerSideEncryption>,
    #[serde(rename = "ifRevisionIs", skip_serializing_if = "Option::is_none")]
    if_revision_is: Option<i64>,
}

impl UpdateRequest {
    fn from_params(params: BucketUpdate) -> Result<Self, Error> {
        Ok(Self {
            bucket_type: params.bucket_type,
            bucket_info: params.bucket_info,
            #[cfg(feature = "unstable-data-plane")]
            cors_rules: params.cors_rules.map(cors::encode_rules).transpose()?,
            #[cfg(feature = "unstable-data-plane")]
            lifecycle_rules: params
                .lifecycle_rules
                .map(lifecycle::LifecycleRules::encode)
                .transpose()?,
            #[cfg(feature = "unstable-data-plane")]
            replication_configuration: params
                .replication_configuration
                .map(replication::encode_configuration)
                .transpose()?,
            #[cfg(feature = "unstable-data-plane")]
            file_lock_enabled: params.file_lock_enabled,
            #[cfg(feature = "unstable-data-plane")]
            default_retention: params.default_retention,
            if_revision_is: params.if_revision_is,
            default_server_side_encryption: params.default_server_side_encryption,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CreateBody<'a> {
    account_id: &'a AccountId,
    bucket_name: &'a str,
    #[serde(flatten)]
    create: &'a CreateRequest,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListBody<'a> {
    account_id: &'a AccountId,
    #[serde(skip_serializing_if = "Option::is_none")]
    bucket_id: Option<&'a BucketId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bucket_name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bucket_types: Option<&'a [BucketType]>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateBody<'a> {
    account_id: &'a AccountId,
    bucket_id: &'a BucketId,
    #[serde(flatten)]
    update: &'a UpdateRequest,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeleteBody<'a> {
    account_id: &'a AccountId,
    bucket_id: &'a BucketId,
}

impl BucketsClient {
    pub(crate) fn new(client: Client) -> Self {
        Self { client }
    }

    /// Sends one bucket API call and parses a success body; a non-success status becomes the
    /// service error with its B2 code preserved.
    async fn call<Req: Serialize, Resp: DeserializeOwned>(
        &self,
        endpoint: &str,
        request: &Req,
    ) -> Result<Resp, Error> {
        let body = serde_json::to_vec(request)
            .map_err(|e| Error::serialization(format!("encoding {endpoint} request: {e}")))?;
        let response = self.client.send_api(endpoint, Bytes::from(body)).await?;
        if !response.status().is_success() {
            return Err(Error::from_api_response(&response));
        }
        serde_json::from_slice(response.body())
            .map_err(|e| Error::serialization(format!("parsing {endpoint} response: {e}")))
    }

    /// Creates the bucket `name`, or returns the existing same-name bucket untouched.
    ///
    /// Looks the name up first; on a hit nothing is created and
    /// `attrs` are not applied, which `existed` reports. A `duplicate_bucket_name` 409 from a race
    /// with another creator is surfaced, not retried.
    pub async fn create(&self, name: &str, attrs: BucketCreate) -> Result<CreatedBucket, Error> {
        #[cfg(feature = "unstable-data-plane")]
        cors::validate_rules(attrs.cors_rules.as_deref())?;
        #[cfg(feature = "unstable-data-plane")]
        lifecycle::validate_rules(attrs.lifecycle_rules.as_ref())?;
        let create = CreateRequest::from_params(attrs)?;
        #[cfg(feature = "unstable-data-plane")]
        replication::validate_configuration(create.replication_configuration.as_ref(), false)?;
        let filter = BucketFilter {
            bucket_name: Some(name.to_string()),
            ..Default::default()
        };
        if let Some(bucket) = self
            .list(&filter)
            .await?
            .into_iter()
            .find(|b| b.bucket_name == name)
        {
            return Ok(CreatedBucket {
                bucket,
                existed: true,
            });
        }
        let account_id = self.client.account_id();
        #[allow(unused_mut)]
        let mut bucket: Bucket = self
            .call(
                "b2_create_bucket",
                &CreateBody {
                    account_id: &account_id,
                    bucket_name: name,
                    create: &create,
                },
            )
            .await?;
        #[cfg(feature = "unstable-data-plane")]
        bucket.capture_identity();
        Ok(CreatedBucket {
            bucket,
            existed: false,
        })
    }

    /// Lists the buckets visible to the key, narrowed by `filter`.
    ///
    /// A key restricted to specific buckets never gets an unfiltered request (the service answers
    /// 401): with no ID/name filter, one request per allowed bucket is issued and merged. Allowed
    /// entries whose bucket was deleted (no name) are skipped.
    pub async fn list(&self, filter: &BucketFilter) -> Result<Vec<Bucket>, Error> {
        let account_id = self.client.account_id();
        let types = filter.bucket_types.as_deref();
        let unscoped = filter.bucket_id.is_none() && filter.bucket_name.is_none();
        let restricted = self.client.allowed().buckets.filter(|_| unscoped);

        let Some(allowed) = restricted else {
            let resp: ListBucketsResponse = self
                .call(
                    "b2_list_buckets",
                    &ListBody {
                        account_id: &account_id,
                        bucket_id: filter.bucket_id.as_ref(),
                        bucket_name: filter.bucket_name.as_deref(),
                        bucket_types: types,
                    },
                )
                .await?;
            #[allow(unused_mut)]
            let mut buckets = resp.buckets;
            #[cfg(feature = "unstable-data-plane")]
            for bucket in &mut buckets {
                bucket.capture_identity();
            }
            return Ok(buckets);
        };
        let mut out = Vec::new();
        for entry in allowed.iter().filter(|e| e.name.is_some()) {
            let resp: ListBucketsResponse = self
                .call(
                    "b2_list_buckets",
                    &ListBody {
                        account_id: &account_id,
                        bucket_id: Some(&entry.id),
                        bucket_name: None,
                        bucket_types: types,
                    },
                )
                .await?;
            #[allow(unused_mut)]
            let mut buckets = resp.buckets;
            #[cfg(feature = "unstable-data-plane")]
            for bucket in &mut buckets {
                bucket.capture_identity();
            }
            out.extend(buckets);
        }
        Ok(out)
    }

    /// Looks a bucket up by exact name; a missing bucket is a not-found error
    /// ([`Error::is_not_found`]).
    pub async fn get(&self, name: &str) -> Result<Bucket, Error> {
        #[cfg(feature = "logging")]
        crate::log::CallLog {
            bucket_name: Some(name),
            ..Default::default()
        }
        .debug();
        let filter = BucketFilter {
            bucket_name: Some(name.to_string()),
            ..Default::default()
        };
        self.list(&filter)
            .await?
            .into_iter()
            .find(|b| b.bucket_name == name)
            .ok_or_else(|| {
                #[cfg(feature = "logging")]
                crate::log::CallLog {
                    bucket_name: Some(name),
                    status: Some(404),
                    ..Default::default()
                }
                .warn();
                Error::api_status(404, format!("bucket {name} not found")).with_code("not_found")
            })
    }

    #[cfg(feature = "unstable-data-plane")]
    pub(super) async fn find_by_id(&self, id: &BucketId) -> Result<Option<Bucket>, Error> {
        let account_id = self.client.account_id();
        let response: ListBucketsResponse = self
            .call(
                "b2_list_buckets",
                &ListBody {
                    account_id: &account_id,
                    bucket_id: Some(id),
                    bucket_name: None,
                    bucket_types: None,
                },
            )
            .await?;
        let mut buckets = response.buckets;
        for bucket in &mut buckets {
            bucket.capture_identity();
        }
        Ok(buckets.into_iter().find(|bucket| &bucket.bucket_id == id))
    }

    /// Updates a bucket, sending only the fields set in `update`.
    ///
    /// Enabling Object Lock reads the bucket first, requiring `listBuckets` and
    /// `readBucketRetentions`. A partial replication update also reads it first, requiring
    /// `listBuckets` and `readBucketReplications`. If the caller did not set `ifRevisionIs`,
    /// these read-modify-write paths pin the observed revision to avoid overwriting concurrent
    /// changes. If the read fails, the typed unreadable error retains the original error as its
    /// source; downcast `std::error::Error::source()` to `Error` to inspect its status and retry
    /// classification. The outer unreadable error itself is not retryable. A stale revision fails with
    /// [`Error::is_conflict`] and is not retried. Other
    /// updates use last-writer-wins unless the caller supplies a revision.
    pub async fn update(
        &self,
        bucket_id: &BucketId,
        update: BucketUpdate,
    ) -> Result<Bucket, Error> {
        #[cfg(feature = "unstable-data-plane")]
        cors::validate_rules(update.cors_rules.as_deref())?;
        #[cfg(feature = "unstable-data-plane")]
        lifecycle::validate_rules(update.lifecycle_rules.as_ref())?;
        self.update_request(bucket_id, UpdateRequest::from_params(update)?)
            .await
    }

    async fn update_request(
        &self,
        bucket_id: &BucketId,
        #[allow(unused_mut)] mut update: UpdateRequest,
    ) -> Result<Bucket, Error> {
        #[cfg(feature = "unstable-data-plane")]
        replication::validate_configuration(update.replication_configuration.as_ref(), true)?;
        #[cfg(feature = "unstable-data-plane")]
        default_lock::validate_update(&update.default_retention)?;
        #[cfg(feature = "unstable-data-plane")]
        self.merge_replication(bucket_id, &mut update).await?;
        #[cfg(feature = "unstable-data-plane")]
        replication::validate_configuration(update.replication_configuration.as_ref(), true)?;
        #[cfg(feature = "unstable-data-plane")]
        self.prepare_file_lock(bucket_id, &mut update).await?;
        let account_id = self.client.account_id();
        #[allow(unused_mut)]
        let mut bucket: Bucket = self
            .call(
                "b2_update_bucket",
                &UpdateBody {
                    account_id: &account_id,
                    bucket_id,
                    update: &update,
                },
            )
            .await?;
        #[cfg(feature = "unstable-data-plane")]
        bucket.capture_identity();
        Ok(bucket)
    }

    /// Deletes an empty bucket. Irreversible, and there is no confirmation. A non-empty bucket
    /// fails with `cannot_delete_non_empty_bucket` (see [`Error::b2_code`]); emptying it is the
    /// caller's job.
    pub async fn delete(&self, bucket_id: &BucketId) -> Result<Bucket, Error> {
        let account_id = self.client.account_id();
        self.call(
            "b2_delete_bucket",
            &DeleteBody {
                account_id: &account_id,
                bucket_id,
            },
        )
        .await
    }
}

#[cfg(test)]
mod tests;
