//! Bucket replication configuration. Key IDs are supplied by the caller and not validated by
//! the SDK. A partial update uses an optimistic revision to avoid losing concurrent changes.
//! [B2 documentation](https://help.backblaze.com/hc/en-us/articles/13721894992155-Cloud-Replication-FAQ)
//! describes the current limit of two replication rules per bucket.
use crate::types::{ApplicationKeyId, BucketId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Maximum replication rules accepted for a source bucket by B2.
pub const MAX_REPLICATION_RULES: usize = 2;

/// Source and destination settings. An absent side is omitted unless explicitly cleared.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ReplicationConfiguration {
    /// Source configuration, when supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_replication_source: Option<ReplicationSource>,
    /// Destination configuration, when supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_replication_destination: Option<ReplicationDestination>,
    #[serde(skip)]
    clear_source: bool,
    #[serde(skip)]
    clear_destination: bool,
    #[serde(flatten)]
    unknown_fields: BTreeMap<String, serde_json::Value>,
}
impl ReplicationConfiguration {
    /// Construct a configuration from its optional sides.
    pub fn new(
        source: Option<ReplicationSource>,
        destination: Option<ReplicationDestination>,
    ) -> Self {
        Self {
            as_replication_source: source,
            as_replication_destination: destination,
            clear_source: false,
            clear_destination: false,
            unknown_fields: BTreeMap::new(),
        }
    }

    /// Clear the source on update; an omitted destination keeps its current value.
    pub fn clear_source(mut self) -> Self {
        self.as_replication_source = None;
        self.clear_source = true;
        self
    }

    /// Clear the destination on update; an omitted source keeps its current value.
    pub fn clear_destination(mut self) -> Self {
        self.as_replication_destination = None;
        self.clear_destination = true;
        self
    }
}
/// Rules and key identifying the source of replication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ReplicationSource {
    /// Source application key ID.
    pub source_application_key_id: ApplicationKeyId,
    /// Rules to apply to source files.
    pub replication_rules: Vec<ReplicationRule>,
    #[serde(flatten)]
    unknown_fields: BTreeMap<String, serde_json::Value>,
}
impl ReplicationSource {
    /// Construct source settings using a key ID and rules.
    pub fn new(key_id: ApplicationKeyId, rules: Vec<ReplicationRule>) -> Self {
        Self {
            source_application_key_id: key_id,
            replication_rules: rules,
            unknown_fields: BTreeMap::new(),
        }
    }
}
/// Destination key IDs indexed by source key ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ReplicationDestination {
    /// Mapping of source to destination application key IDs.
    pub source_to_destination_key_mapping: BTreeMap<ApplicationKeyId, ApplicationKeyId>,
    #[serde(flatten)]
    unknown_fields: BTreeMap<String, serde_json::Value>,
}
impl ReplicationDestination {
    /// Construct destination settings from a key mapping.
    pub fn new(mapping: BTreeMap<ApplicationKeyId, ApplicationKeyId>) -> Self {
        Self {
            source_to_destination_key_mapping: mapping,
            unknown_fields: BTreeMap::new(),
        }
    }
}
/// A replication rule. `new` enables rules at priority 128 and matches all files.
/// Absent `isEnabled` and `priority` fields in service JSON decode to `false` and `0`;
/// include them explicitly when deserializing stored write settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ReplicationRule {
    /// Rule name.
    pub replication_rule_name: String,
    /// Destination bucket ID.
    pub destination_bucket_id: BucketId,
    /// File name prefix; an empty prefix matches all files.
    #[serde(default)]
    pub file_name_prefix: String,
    /// Whether to include existing files.
    #[serde(default)]
    pub include_existing_files: bool,
    /// Whether this rule is enabled.
    #[serde(default)]
    pub is_enabled: bool,
    /// Priority; absent response values decode to zero.
    #[serde(default)]
    pub priority: u32,
    #[serde(flatten)]
    unknown_fields: BTreeMap<String, serde_json::Value>,
}
impl ReplicationRule {
    /// Construct an enabled rule for a destination bucket.
    pub fn new(name: impl Into<String>, destination: BucketId) -> Self {
        Self {
            replication_rule_name: name.into(),
            destination_bucket_id: destination,
            file_name_prefix: String::new(),
            include_existing_files: false,
            is_enabled: true,
            priority: 128,
            unknown_fields: BTreeMap::new(),
        }
    }
}

pub(super) fn encode_configuration(
    config: ReplicationConfiguration,
) -> Result<serde_json::Value, crate::error::Error> {
    let clear_source = config.clear_source;
    let clear_destination = config.clear_destination;
    let mut raw = serde_json::to_value(config)
        .map_err(|_| crate::error::Error::serialization("encoding replication configuration"))?;
    if clear_source {
        raw["asReplicationSource"] = serde_json::Value::Null;
    }
    if clear_destination {
        raw["asReplicationDestination"] = serde_json::Value::Null;
    }
    Ok(raw)
}

pub(super) fn validate_configuration(
    raw: Option<&serde_json::Value>,
    allow_clear: bool,
) -> Result<(), crate::error::Error> {
    let Some(raw) = raw else {
        return Ok(());
    };
    let config: ReplicationConfiguration = serde_json::from_value(raw.clone())
        .map_err(|_| crate::error::Error::invalid_config("invalid replication configuration"))?;
    let source_empty = config.as_replication_source.is_none();
    let clear_source = raw
        .get("asReplicationSource")
        .is_some_and(serde_json::Value::is_null);
    let clear_destination = raw
        .get("asReplicationDestination")
        .is_some_and(serde_json::Value::is_null);
    let clearing_one_side = clear_source != clear_destination;
    if source_empty
        && config.as_replication_destination.is_none()
        && !(allow_clear && clearing_one_side && config.as_replication_source.is_none())
    {
        return Err(crate::error::Error::invalid_config(
            "empty replication configuration",
        ));
    }
    if config
        .as_replication_destination
        .as_ref()
        .is_some_and(|destination| destination.source_to_destination_key_mapping.is_empty())
    {
        return Err(crate::error::Error::invalid_config(
            "empty replication destination mapping is unsupported",
        ));
    }
    if let Some(source) = config.as_replication_source
        && (source.replication_rules.len() > MAX_REPLICATION_RULES
            || source
                .replication_rules
                .iter()
                .any(|r| r.replication_rule_name.is_empty()))
    {
        return Err(crate::error::Error::invalid_config(
            "invalid replication rules",
        ));
    }
    Ok(())
}

impl crate::buckets::BucketCreate {
    /// Set replication using typed configuration; validation occurs before create.
    pub fn with_replication_configuration(mut self, config: ReplicationConfiguration) -> Self {
        self.replication_configuration = Some(config);
        self
    }
}
impl crate::buckets::BucketUpdate {
    /// Set replication using typed configuration; a partial update preserves the other side.
    pub fn with_replication_configuration(mut self, config: ReplicationConfiguration) -> Self {
        self.replication_configuration = Some(config);
        self
    }
}

impl crate::buckets::BucketsClient {
    pub(super) async fn merge_replication(
        &self,
        id: &crate::types::BucketId,
        update: &mut super::UpdateRequest,
    ) -> Result<(), crate::error::Error> {
        use crate::error::{Error, ErrorKind};
        let Some(config) = update.replication_configuration.as_ref() else {
            return Ok(());
        };
        let supplied_source = config.get("asReplicationSource").is_some();
        let supplied_destination = config.get("asReplicationDestination").is_some();
        let clearing = config
            .get("asReplicationSource")
            .is_some_and(serde_json::Value::is_null)
            || config
                .get("asReplicationDestination")
                .is_some_and(serde_json::Value::is_null);
        if supplied_source && supplied_destination && !clearing {
            return Ok(());
        }
        let unreadable = || {
            Error::new(
                ErrorKind::ReplicationUnreadable,
                "cannot safely read existing bucket replication settings",
            )
        };
        let bucket = self
            .find_by_id(id)
            .await
            .map_err(|error| unreadable().with_source(Box::new(error)))?
            .ok_or_else(unreadable)?;
        let current = match bucket.replication_configuration {
            Some(envelope) if !envelope.is_client_authorized_to_read => return Err(unreadable()),
            Some(envelope) => envelope.value,
            None => None,
        };
        if let Some(current) = current {
            let current = current.as_object().ok_or_else(unreadable)?;
            let config = update
                .replication_configuration
                .as_mut()
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(unreadable)?;
            for (supplied, key) in [
                (supplied_source, "asReplicationSource"),
                (supplied_destination, "asReplicationDestination"),
            ] {
                if !supplied && let Some(value) = current.get(key).filter(|v| !v.is_null()) {
                    config.insert(key.to_owned(), value.clone());
                }
            }
        }
        if update.if_revision_is.is_none() {
            update.if_revision_is = Some(bucket.revision);
        }
        Ok(())
    }
}

/// Read authorization state of a bucket's replication configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReplicationRead {
    /// No settings have been configured.
    Absent,
    /// The calling key cannot read these settings.
    Hidden,
    /// The settings are visible to the calling key.
    Visible(ReplicationConfiguration),
}
impl crate::buckets::Bucket {
    /// Decode the response while distinguishing absent, hidden, and visible settings.
    pub fn typed_replication_configuration(&self) -> Result<ReplicationRead, crate::error::Error> {
        match &self.replication_configuration {
            None => Ok(ReplicationRead::Absent),
            Some(envelope) if !envelope.is_client_authorized_to_read => Ok(ReplicationRead::Hidden),
            Some(envelope) => match &envelope.value {
                None => Ok(ReplicationRead::Absent),
                Some(value) => serde_json::from_value(value.clone())
                    .map(ReplicationRead::Visible)
                    .map_err(|_| {
                        crate::error::Error::serialization(
                            "invalid replication configuration in bucket response",
                        )
                    }),
            },
        }
    }
}

#[cfg(test)]
#[path = "replication_tests.rs"]
mod tests;
