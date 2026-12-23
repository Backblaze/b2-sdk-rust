//! Typed bucket lifecycle rules and loss-aware read–modify–write helpers.
//!
//! Lifecycle rules can permanently delete data. An empty prefix matches the entire bucket; use it
//! only when that scope is intended. Rules replace the whole list, so use a bucket revision when
//! updating to avoid overwriting a concurrent change. See the
//! [B2 lifecycle reference](https://www.backblaze.com/docs/cloud-storage-lifecycle-rules).
//!
//! ```
//! use backblaze::buckets::{BucketCreate, BucketUpdate};
//! use backblaze::buckets::lifecycle::LifecycleRule;
//! let rule = LifecycleRule::new("logs/").with_days_from_hiding_to_deleting(Some(7));
//! let create = BucketCreate::default().with_lifecycle_rules(vec![rule]);
//! let keep = BucketUpdate::default();
//! let clear = BucketUpdate::default().with_lifecycle_rules(Vec::<LifecycleRule>::new());
//! assert!(create.lifecycle_rules.is_some() && keep.lifecycle_rules.is_none() && clear.lifecycle_rules.unwrap().rules().is_empty());
//! ```
use crate::buckets::{Bucket, BucketCreate, BucketUpdate};
use crate::error::Error;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const DAY_FIELDS: [&str; 3] = [
    "daysFromUploadingToHiding",
    "daysFromHidingToDeleting",
    "daysFromStartingToCancelingUnfinishedLargeFiles",
];

/// A lifecycle rule. An empty prefix applies to all files in the bucket and can delete data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct LifecycleRule {
    file_name_prefix: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    days_from_uploading_to_hiding: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    days_from_hiding_to_deleting: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    days_from_starting_to_canceling_unfinished_large_files: Option<u32>,
    #[serde(flatten)]
    unknown_fields: serde_json::Map<String, Value>,
    #[serde(skip)]
    null_days: [bool; 3],
}
impl LifecycleRule {
    /// Construct a rule for `prefix`; an empty prefix matches every file in the bucket.
    /// At least one positive day count must be set before sending, or create and update return
    /// `InvalidConfig`.
    pub fn new(prefix: impl Into<String>) -> Self {
        Self {
            file_name_prefix: prefix.into(),
            days_from_uploading_to_hiding: None,
            days_from_hiding_to_deleting: None,
            days_from_starting_to_canceling_unfinished_large_files: None,
            unknown_fields: serde_json::Map::new(),
            null_days: [false; 3],
        }
    }
    /// Set days from upload to hiding; use `None` to omit the setting.
    ///
    /// ```
    /// # use backblaze::buckets::lifecycle::*;
    /// # use backblaze::{types::*, encryption::SseCustomerKey, transport::HttpTransport, auth::SessionStore}; use std::{sync::Arc, time::Duration};
    /// # fn configure(options: LifecycleRule, days: Option<u32>) {
    /// let options = options.with_days_from_uploading_to_hiding(days);
    /// # let _ = options;
    /// # }
    /// ```
    pub fn with_days_from_uploading_to_hiding(mut self, days: Option<u32>) -> Self {
        self.days_from_uploading_to_hiding = days;
        self.null_days[0] = false;
        self
    }
    /// Set days from hiding to deletion; use `None` to omit the setting.
    ///
    /// ```
    /// # use backblaze::buckets::lifecycle::*;
    /// # use backblaze::{types::*, encryption::SseCustomerKey, transport::HttpTransport, auth::SessionStore}; use std::{sync::Arc, time::Duration};
    /// # fn configure(options: LifecycleRule, days: Option<u32>) {
    /// let options = options.with_days_from_hiding_to_deleting(days);
    /// # let _ = options;
    /// # }
    /// ```
    pub fn with_days_from_hiding_to_deleting(mut self, days: Option<u32>) -> Self {
        self.days_from_hiding_to_deleting = days;
        self.null_days[1] = false;
        self
    }
    /// Set days from starting to canceling an unfinished large file.
    ///
    /// ```
    /// # use backblaze::buckets::lifecycle::*;
    /// # use backblaze::{types::*, encryption::SseCustomerKey, transport::HttpTransport, auth::SessionStore}; use std::{sync::Arc, time::Duration};
    /// # fn configure(options: LifecycleRule, days: Option<u32>) {
    /// let options = options.with_days_from_starting_to_canceling(days);
    /// # let _ = options;
    /// # }
    /// ```
    pub fn with_days_from_starting_to_canceling(mut self, days: Option<u32>) -> Self {
        self.days_from_starting_to_canceling_unfinished_large_files = days;
        self.null_days[2] = false;
        self
    }
    /// Change the prefix. An empty prefix matches every file in the bucket.
    ///
    /// ```
    /// # use backblaze::buckets::lifecycle::*;
    /// # use backblaze::{types::*, encryption::SseCustomerKey, transport::HttpTransport, auth::SessionStore}; use std::{sync::Arc, time::Duration};
    /// # fn configure(options: LifecycleRule, prefix: impl Into<String>) {
    /// let options = options.with_prefix(prefix);
    /// # let _ = options;
    /// # }
    /// ```
    pub fn with_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.file_name_prefix = prefix.into();
        self
    }
    /// Return the file-name prefix; empty means the entire bucket.
    pub fn prefix(&self) -> &str {
        &self.file_name_prefix
    }
    /// Return the upload-to-hide interval.
    ///
    /// ```
    /// # use backblaze::buckets::lifecycle::LifecycleRule;
    /// # fn inspect(value: &LifecycleRule) {
    /// let field = value.days_from_uploading_to_hiding();
    /// # let _ = field;
    /// # }
    /// ```
    pub fn days_from_uploading_to_hiding(&self) -> Option<u32> {
        self.days_from_uploading_to_hiding
    }
    /// Return the hide-to-delete interval.
    ///
    /// ```
    /// # use backblaze::buckets::lifecycle::LifecycleRule;
    /// # fn inspect(value: &LifecycleRule) {
    /// let field = value.days_from_hiding_to_deleting();
    /// # let _ = field;
    /// # }
    /// ```
    pub fn days_from_hiding_to_deleting(&self) -> Option<u32> {
        self.days_from_hiding_to_deleting
    }
    /// Return the unfinished-large-file cancellation interval.
    ///
    /// ```
    /// # use backblaze::buckets::lifecycle::LifecycleRule;
    /// # fn inspect(value: &LifecycleRule) {
    /// let field = value.days_from_starting_to_canceling();
    /// # let _ = field;
    /// # }
    /// ```
    pub fn days_from_starting_to_canceling(&self) -> Option<u32> {
        self.days_from_starting_to_canceling_unfinished_large_files
    }
}
/// A typed list of lifecycle rules. Deserializing a JSON array retains unknown fields and explicit
/// null day counts for subsequent requests.
#[derive(Debug, Clone)]
pub struct LifecycleRules {
    rules: Vec<LifecycleRule>,
}
impl From<Vec<LifecycleRule>> for LifecycleRules {
    fn from(rules: Vec<LifecycleRule>) -> Self {
        Self { rules }
    }
}
impl<'de> Deserialize<'de> for LifecycleRules {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::from_values(Vec::<Value>::deserialize(deserializer)?)
            .map_err(serde::de::Error::custom)
    }
}
impl LifecycleRules {
    fn from_values(values: impl IntoIterator<Item = Value>) -> Result<Self, serde_json::Error> {
        let rules = values
            .into_iter()
            .map(|value| {
                let null_days = DAY_FIELDS.map(|name| value.get(name) == Some(&Value::Null));
                let mut rule: LifecycleRule = serde_json::from_value(value)?;
                rule.null_days = null_days;
                Ok(rule)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { rules })
    }

    /// Return the rules in service order.
    pub fn rules(&self) -> &[LifecycleRule] {
        &self.rules
    }
    /// Edit the rules. Parsed rules retain unknown fields when cloned or edited; a rule
    /// constructed with [`LifecycleRule::new`] starts without unknown fields.
    pub fn rules_mut(&mut self) -> &mut Vec<LifecycleRule> {
        &mut self.rules
    }
    pub(super) fn encode(self) -> Result<Vec<Value>, Error> {
        self.rules
            .into_iter()
            .map(|rule| {
                let null_days = rule.null_days;
                let mut value = serde_json::to_value(rule)
                    .map_err(|_| Error::serialization("encoding lifecycle rule"))?;
                if let Value::Object(ref mut fields) = value {
                    for (name, is_null) in DAY_FIELDS.into_iter().zip(null_days) {
                        if is_null {
                            fields.insert(name.to_owned(), Value::Null);
                        }
                    }
                }
                Ok(value)
            })
            .collect()
    }
}
impl BucketCreate {
    /// Set all lifecycle rules. An empty prefix can delete data throughout the bucket.
    pub fn with_lifecycle_rules(mut self, rules: impl Into<LifecycleRules>) -> Self {
        self.lifecycle_rules = Some(rules.into());
        self
    }
}
impl BucketUpdate {
    /// Replace all lifecycle rules; an empty list clears them. An empty prefix matches all files.
    pub fn with_lifecycle_rules(mut self, rules: impl Into<LifecycleRules>) -> Self {
        self.lifecycle_rules = Some(rules.into());
        self
    }
}
impl Bucket {
    /// Parse rules, retaining unknown fields for subsequent updates.
    pub fn typed_lifecycle_rules(&self) -> Result<LifecycleRules, Error> {
        LifecycleRules::from_values(self.lifecycle_rules.iter().cloned())
            .map_err(|_| Error::serialization("invalid lifecycle rule in bucket response"))
    }
}
pub(super) fn validate_rules(rules: Option<&LifecycleRules>) -> Result<(), Error> {
    for rule in rules.into_iter().flat_map(LifecycleRules::rules) {
        let counts = [
            rule.days_from_uploading_to_hiding,
            rule.days_from_hiding_to_deleting,
            rule.days_from_starting_to_canceling_unfinished_large_files,
        ];
        if counts.iter().all(Option::is_none) || counts.contains(&Some(0)) {
            return Err(Error::invalid_config(
                "lifecycle rule needs at least one positive day count",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "lifecycle_tests.rs"]
mod tests;
