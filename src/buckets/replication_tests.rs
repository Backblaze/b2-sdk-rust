use super::*;
use crate::buckets::{BucketCreate, BucketUpdate};
use crate::types::bucket::{ListBucketsResponse, ReadAuthorized};
use crate::types::{ApplicationKeyId, BucketId};
use serde_json::json;

#[test]
fn replication_configuration_encodes_sides_and_validates_rule_limits() {
    let rule = ReplicationRule::new("images", BucketId::new("destination-id").unwrap());
    let config = ReplicationConfiguration::new(
        Some(ReplicationSource::new(
            ApplicationKeyId::new("source-key").unwrap(),
            vec![rule.clone()],
        )),
        Some(ReplicationDestination::new(BTreeMap::from([(
            ApplicationKeyId::new("source-key").unwrap(),
            ApplicationKeyId::new("destination-key").unwrap(),
        )]))),
    );
    let expected = json!({
        "asReplicationSource": {"sourceApplicationKeyId": "source-key", "replicationRules": [{
            "replicationRuleName": "images", "destinationBucketId":"destination-id",
            "fileNamePrefix":"", "includeExistingFiles":false, "isEnabled":true, "priority":128
        }]},
        "asReplicationDestination":{"sourceToDestinationKeyMapping":{"source-key":"destination-key"}}
    });
    let create = BucketCreate::default().with_replication_configuration(config.clone());
    let update = BucketUpdate::default().with_replication_configuration(config);
    assert_eq!(
        encode_configuration(create.replication_configuration.clone().unwrap()).unwrap(),
        expected
    );
    assert_eq!(
        update.replication_configuration,
        create.replication_configuration
    );
    assert!(validate_configuration(Some(&expected), false).is_ok());
    assert!(validate_configuration(None, false).is_ok());

    for (bad, message) in [
        (json!(false), "invalid replication configuration"),
        (json!({}), "empty replication configuration"),
        (
            json!({"asReplicationDestination":{"sourceToDestinationKeyMapping":{}}}),
            "empty replication destination mapping",
        ),
        (
            json!({"asReplicationSource":{"sourceApplicationKeyId":"source-key","replicationRules":[rule.clone(),rule.clone(),rule]}}),
            "invalid replication rules",
        ),
    ] {
        let error = validate_configuration(Some(&bad), false).unwrap_err();
        assert_eq!(error.kind(), crate::ErrorKind::InvalidConfig);
        assert!(error.to_string().contains(message));
    }
    let empty_source_with_clear = json!({
        "asReplicationSource": {"sourceApplicationKeyId": "", "replicationRules": []},
        "asReplicationDestination": null
    });
    assert_eq!(
        validate_configuration(Some(&empty_source_with_clear), true)
            .unwrap_err()
            .kind(),
        crate::ErrorKind::InvalidConfig
    );
}

#[test]
fn replication_read_hides_values_without_authority_and_rejects_invalid_shapes() {
    let listing: ListBucketsResponse = serde_json::from_str(include_str!(
        "../../tests/fixtures/v4/list_buckets_full_settings.json"
    ))
    .unwrap();
    let mut bucket = listing.buckets.into_iter().next().unwrap();
    bucket.replication_configuration = None;
    assert_eq!(
        bucket.typed_replication_configuration().unwrap(),
        ReplicationRead::Absent
    );
    bucket.replication_configuration = Some(ReadAuthorized {
        is_client_authorized_to_read: false,
        value: Some(json!(false)),
    });
    assert_eq!(
        bucket.typed_replication_configuration().unwrap(),
        ReplicationRead::Hidden
    );
    bucket
        .replication_configuration
        .as_mut()
        .unwrap()
        .is_client_authorized_to_read = true;
    let error = bucket.typed_replication_configuration().unwrap_err();
    assert_eq!(error.kind(), crate::ErrorKind::Serialization);
    bucket.replication_configuration.as_mut().unwrap().value = None;
    assert_eq!(
        bucket.typed_replication_configuration().unwrap(),
        ReplicationRead::Absent
    );
    bucket.replication_configuration.as_mut().unwrap().value = Some(json!({}));
    assert_eq!(
        bucket.typed_replication_configuration().unwrap(),
        ReplicationRead::Visible(ReplicationConfiguration::default())
    );
}

#[test]
fn replication_round_trip_retains_unknown_fields_at_every_level() {
    let raw = json!({
        "futureConfig": {"version": 2},
        "asReplicationSource": {
            "sourceApplicationKeyId": "source-key",
            "futureSource": true,
            "replicationRules": [{
                "replicationRuleName": "backup", "destinationBucketId": "destination",
                "fileNamePrefix": "", "includeExistingFiles": false, "isEnabled": true, "priority": 128,
                "futureRule": ["value"]
            }]
        },
        "asReplicationDestination": {
            "sourceToDestinationKeyMapping": {"source-key": "destination-key"},
            "futureDestination": null
        }
    });
    let config: ReplicationConfiguration = serde_json::from_value(raw.clone()).unwrap();
    assert_eq!(serde_json::to_value(config).unwrap(), raw);
}

#[test]
fn replication_ids_are_typed_and_rule_limit_is_named() {
    let source_key = ApplicationKeyId::new("source-key").unwrap();
    let destination_key = ApplicationKeyId::new("destination-key").unwrap();
    let bucket = BucketId::new("destination-id").unwrap();
    let rule = ReplicationRule::new("typed", bucket.clone());
    let source = ReplicationSource::new(source_key.clone(), vec![rule.clone()]);
    let destination = ReplicationDestination::new(BTreeMap::from([(
        source_key.clone(),
        destination_key.clone(),
    )]));
    let _: &BucketId = &rule.destination_bucket_id;
    let _: &ApplicationKeyId = &source.source_application_key_id;
    let _: &ApplicationKeyId = destination
        .source_to_destination_key_mapping
        .get(&source_key)
        .unwrap();
    assert_eq!(source.source_application_key_id, source_key);
    assert_eq!(rule.destination_bucket_id, bucket);
    assert_eq!(MAX_REPLICATION_RULES, 2);
    let too_many = json!({"asReplicationSource":{
        "sourceApplicationKeyId":"source-key",
        "replicationRules": vec![rule; MAX_REPLICATION_RULES + 1]
    }});
    assert!(validate_configuration(Some(&too_many), false).is_err());
}
