//! Bucket default Object Lock settings.
//!
//! Object Lock cannot be disabled after it is enabled. Compliance retention cannot be shortened
//! or removed; a mistaken default can make subsequently uploaded versions undeletable for its
//! full duration. Setting retention needs `writeBucketRetentions`; reading it needs
//! `readBucketRetentions`. B2 enforces its upper duration limits. Clearing the default uses
//! `{"mode":null}`, which clears the default while Object Lock remains enabled.
//!
//! ```
//! use backblaze::buckets::{BucketCreate, BucketUpdate};
//! use backblaze::buckets::default_lock::{DefaultRetention, RetentionPeriod, RetentionUpdate};
//! use backblaze::types::RetentionMode;
//! // Create with Object Lock enabled; submit the retention in a later update.
//! let mut create = BucketCreate::default();
//! create.file_lock_enabled = Some(true);
//! let retention = DefaultRetention::new(RetentionMode::Governance, RetentionPeriod::Days(std::num::NonZeroU32::new(7).unwrap()))?;
//! let mut set = BucketUpdate::default();
//! set.default_retention = RetentionUpdate::Set(retention);
//! let keep = BucketUpdate::default();
//! let mut clear = BucketUpdate::default();
//! clear.default_retention = RetentionUpdate::Clear;
//! assert!(serde_json::from_str::<DefaultRetention>(r#"{"mode":"compliance","period":{"unit":"years","duration":0}}"#).is_err());
//! # let _ = (create, set, keep, clear);
//! # Ok::<(), backblaze::Error>(())
//! ```
use crate::error::Error;
use crate::types::RetentionMode;
use serde::{Deserialize, Deserializer, Serialize};
use std::num::NonZeroU32;

/// A nonzero retention period in days or years. The service enforces upper bounds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "unit", content = "duration", rename_all = "lowercase")]
#[non_exhaustive]
pub enum RetentionPeriod {
    /// Retain for this many days.
    Days(NonZeroU32),
    /// Retain for this many years.
    Years(NonZeroU32),
}
/// A default retention mode and period for newly uploaded files.
/// Deserializing a write value rejects unknown modes; bucket responses preserve them through
/// `Bucket::typed_file_lock_configuration`, but they cannot be sent back as an update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct DefaultRetention {
    mode: RetentionMode,
    period: RetentionPeriod,
}
impl DefaultRetention {
    /// Construct retention; zero duration and unknown write modes are rejected.
    pub fn new(mode: RetentionMode, period: RetentionPeriod) -> Result<Self, Error> {
        let value = Self { mode, period };
        value.validate()?;
        Ok(value)
    }
    /// Return the retention mode.
    pub fn mode(&self) -> &RetentionMode {
        &self.mode
    }
    /// Return the retention period.
    pub fn period(&self) -> &RetentionPeriod {
        &self.period
    }
    fn validate(&self) -> Result<(), Error> {
        if matches!(self.mode, RetentionMode::Unknown(_)) {
            return Err(Error::invalid_config("invalid default retention"));
        }
        Ok(())
    }
}

// Service responses can carry future modes; write-facing deserialization rejects them.
#[derive(Deserialize)]
struct ReadableDefaultRetention {
    mode: RetentionMode,
    period: RetentionPeriod,
}

impl<'de> Deserialize<'de> for DefaultRetention {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = ReadableDefaultRetention::deserialize(deserializer)?;
        Self::new(raw.mode, raw.period).map_err(serde::de::Error::custom)
    }
}

/// How a bucket update treats the default retention.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum RetentionUpdate {
    /// Leave the stored default unchanged.
    #[default]
    Keep,
    /// Replace the default retention.
    Set(DefaultRetention),
    /// Clear the default with `{"mode":null}` while keeping Object Lock enabled.
    Clear,
}
impl RetentionUpdate {
    pub(super) fn is_keep(&self) -> bool {
        matches!(self, Self::Keep)
    }
}
pub(super) fn serialize_update<S: serde::Serializer>(
    update: &RetentionUpdate,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match update {
        RetentionUpdate::Keep => serializer.serialize_none(),
        RetentionUpdate::Set(value) => value.serialize(serializer),
        RetentionUpdate::Clear => serde_json::json!({"mode":null}).serialize(serializer),
    }
}
pub(super) fn validate_update(value: &RetentionUpdate) -> Result<(), Error> {
    if let RetentionUpdate::Set(retention) = value {
        retention.validate()?;
    }
    Ok(())
}

/// Read authorization state of bucket Object Lock settings.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FileLockRead {
    /// The response has no readable configuration value.
    Absent,
    /// The calling key cannot read the settings.
    Hidden,
    /// A readable configuration.
    Visible(FileLockConfiguration),
}
/// Parsed Object Lock settings returned by B2.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FileLockConfiguration {
    /// Whether Object Lock is enabled.
    pub is_file_lock_enabled: bool,
    /// The default retention, if both mode and unit are present. Unknown service modes are readable.
    pub default_retention: Option<DefaultRetention>,
}
impl crate::buckets::Bucket {
    /// Decode Object Lock settings, distinguishing hidden, absent, and visible values.
    pub fn typed_file_lock_configuration(&self) -> Result<FileLockRead, Error> {
        let Some(envelope) = &self.file_lock_configuration else {
            return Ok(FileLockRead::Absent);
        };
        if !envelope.is_client_authorized_to_read {
            return Ok(FileLockRead::Hidden);
        }
        let Some(value) = &envelope.value else {
            return Ok(FileLockRead::Absent);
        };
        let enabled = value
            .get("isFileLockEnabled")
            .and_then(serde_json::Value::as_bool)
            .ok_or_else(|| Error::serialization("invalid Object Lock response"))?;
        let default_retention = value
            .get("defaultRetention")
            .filter(|v| !v["mode"].is_null() && !v["period"]["unit"].is_null())
            .map(|v| {
                ReadableDefaultRetention::deserialize(v)
                    .map(|raw| DefaultRetention {
                        mode: raw.mode,
                        period: raw.period,
                    })
                    .map_err(|_| Error::serialization("invalid default retention response"))
            })
            .transpose()?;
        Ok(FileLockRead::Visible(FileLockConfiguration {
            is_file_lock_enabled: enabled,
            default_retention,
        }))
    }
}

impl crate::buckets::BucketsClient {
    pub(super) async fn prepare_file_lock(
        &self,
        id: &crate::types::BucketId,
        update: &mut super::UpdateRequest,
    ) -> Result<(), Error> {
        if update.file_lock_enabled != Some(true) {
            return Ok(());
        }
        let unreadable = || {
            Error::new(
                crate::error::ErrorKind::ObjectLockUnreadable,
                "cannot safely read bucket Object Lock settings",
            )
        };
        let bucket = self
            .find_by_id(id)
            .await
            .map_err(|error| unreadable().with_source(Box::new(error)))?
            .ok_or_else(unreadable)?;
        match bucket
            .typed_file_lock_configuration()
            .map_err(|error| unreadable().with_source(Box::new(error)))?
        {
            FileLockRead::Visible(config) if config.is_file_lock_enabled => {
                update.file_lock_enabled = None
            }
            FileLockRead::Visible(_) => {}
            FileLockRead::Absent | FileLockRead::Hidden => return Err(unreadable()),
        }
        if update.if_revision_is.is_none() {
            update.if_revision_is = Some(bucket.revision);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "default_lock_tests.rs"]
mod tests;
