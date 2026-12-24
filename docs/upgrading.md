---
type: reference
title: "Upgrading"
description: "What callers must change across each release."
status: draft
stale_after: 2027-05-30T00:00:00Z
owner: team:applied-ai
---

# Upgrading

The SDK is pre-1.0, so minor releases may include breaking changes. Pin a version and review this guide before upgrading.

## 0.2.0

### Default HTTP transport

**Breaking:** The built-in transport is now `backblaze::transport::DefaultHttpTransport`,
its builder is `DefaultHttpTransportBuilder`, and its default Cargo feature is `http`.
Rename `ReqwestTransport` and `ReqwestTransportBuilder` imports and select `http` when
listing features explicitly. The old concrete type names remain deprecated aliases
for this release, and `reqwest-backend` remains a deprecated feature alias that
enables `http`. The `HttpTransport` trait keeps its name for custom backends.

**Breaking:** `StoredSession::authorization_token` and
`AuthorizeAccountResponse::authorization_token` are now `Secret<String>`, matching
`UploadUrlResponse`. Read the value with `.expose()` and construct it with
`Secret::new(..)`. Check calls to `to_string()` and `format!` by hand. They still
compile and now return `[REDACTED]` for display formatting.

```rust
use backblaze::{Secret, auth::StoredSession, types::auth::AuthorizeAccountResponse};

fn update_session(session: &mut StoredSession, response: &AuthorizeAccountResponse) {
    let token = response.authorization_token.expose();
    session.authorization_token = Secret::new(token.clone());
}
```

Custom session stores that save JSON must continue to use
`StoredSession::to_persisted_json()`. Files written by earlier releases still load.
A hand-edited session file with a duplicate recognized field, such as
`authorizationToken`, is treated as invalid and causes a new authorization.

### Bucket retention and replication IDs

**Breaking:** `RetentionPeriod::Days` and `Years` now contain `NonZeroU32`. Construct a
period with `NonZeroU32::new(duration)` and handle `None` for zero. Deserializing
`DefaultRetention` for a write now rejects zero durations and unknown modes. A future
mode returned by B2 is still readable and serializable through
`Bucket::typed_file_lock_configuration()`, but cannot be constructed with
`DefaultRetention::new` or sent in a bucket update.

```rust,ignore
use std::num::NonZeroU32;
let days = NonZeroU32::new(duration).ok_or("retention must be nonzero")?;
let retention = DefaultRetention::new(RetentionMode::Governance, RetentionPeriod::Days(days))?;
```

**Breaking:** `ReplicationSource::source_application_key_id` and
`ReplicationDestination::source_to_destination_key_mapping` now use
`ApplicationKeyId`; `ReplicationRule::destination_bucket_id` now uses `BucketId`.
Construct IDs with `ApplicationKeyId::new(..)` and `BucketId::new(..)`, then pass them to
the replication constructors. Read their wire values with `.as_str()` rather than
comparing them directly with strings. Empty IDs fail during deserialization.

### Bucket request parameters

The CORS, lifecycle and replication setters on `BucketCreate` and `BucketUpdate` return
`Self`. Remove `?` or `.unwrap()` from all three setters. Validation runs in `create` and
`update` before the first API request.

Before:

```rust,ignore
let update = BucketUpdate::default().with_cors_rules(cors)?;
let update = update.with_lifecycle_rules(lifecycle).unwrap();
let update = update.with_replication_configuration(replication)?;
```

After:

```rust,ignore
let update = BucketUpdate::default()
    .with_cors_rules(cors)
    .with_lifecycle_rules(lifecycle)
    .with_replication_configuration(replication);
```

Direct assignment now takes `Vec<CorsRule>`, `LifecycleRules` and
`ReplicationConfiguration`. Use typed constructors, or decode stored JSON into those types
before assigning it. Deserialize the lifecycle array directly into `LifecycleRules` to preserve
explicitly null day fields. When editing rules read from B2, use `Bucket::typed_lifecycle_rules()`.
`CorsRule` omits empty optional header lists when sent, which B2 treats the same as empty lists.

Before:

```rust,ignore
update.cors_rules = Some(cors_json);
update.lifecycle_rules = Some(lifecycle_json);
update.replication_configuration = Some(replication_json);
```

After:

```rust,ignore
use backblaze::buckets::{cors::CorsRule, lifecycle::LifecycleRules, replication::ReplicationConfiguration};
use serde_json::Value;

update.cors_rules = Some(serde_json::from_value::<Vec<CorsRule>>(Value::Array(cors_json))?);
update.lifecycle_rules = Some(
    serde_json::from_value::<LifecycleRules>(Value::Array(lifecycle_json))?,
);
update.replication_configuration = Some(
    serde_json::from_value::<ReplicationConfiguration>(replication_json)?,
);
```

Include `isEnabled` and `priority` explicitly when parsing replication JSON. If omitted,
they decode as `false` and `0` and both values are sent. Omitted `fileNamePrefix` and
`includeExistingFiles` are sent as `""` and `false`. An explicitly null replication side is
omitted, as it was when using the typed builders. `ReplicationRule::new(name, destination)`
sets `isEnabled` to `true` and `priority` to `128`.

Before, raw replication JSON could leave these keys out of the request. When migrating a
stored rule, set the intended values before decoding it:

```rust,ignore
rule_json["isEnabled"] = serde_json::json!(true);
rule_json["priority"] = serde_json::json!(128);
let rule: ReplicationRule = serde_json::from_value(rule_json)?;
```

`BucketCreate` is non-exhaustive. Start with `default()` and assign fields.

Before:

```rust,ignore
let create = BucketCreate { bucket_info: Some(info), ..Default::default() };
```

After:

```rust,ignore
let mut create = BucketCreate::default();
create.bucket_info = Some(info);
```

`BucketCreate`, `BucketUpdate` and `RetentionUpdate` no longer implement `Serialize`.
Keep a serializable type for any settings your application stores. `DefaultRetention` and
the individual rule types still implement `Serialize`. If you store update intent, preserve the
three retention states so clearing retention stays distinct from leaving it unchanged.

Before:

```rust,ignore
let saved = serde_json::to_value(&update)?;
```

After:

```rust,ignore
#[derive(serde::Serialize)]
enum SavedRetentionUpdate {
    Keep,
    Set(DefaultRetention),
    Clear,
}

let saved = serde_json::to_value(SavedRetentionUpdate::Set(retention))?;
```

CORS, lifecycle, replication and Object Lock enablement require `unstable-data-plane` on
both request types. Default features already enable it. If you turn off default features,
add it explicitly. Default server-side encryption is available either way.

Before:

```toml
backblaze = { version = "0.1", default-features = false, features = ["reqwest-backend"] }
```

After:

```toml
backblaze = { version = "0.2", default-features = false, features = ["http", "unstable-data-plane"] }
```

## 0.1.0

The published package and library are named `backblaze`; prerelease code used `b2_sdk`. Builder methods use the `with_` prefix.

Before (prerelease):

```rust,ignore
use b2_sdk::ClientOptions;
let options = ClientOptions::new().user_agent_suffix("my-app");
```

After:

```rust
use backblaze::ClientOptions;
let options = ClientOptions::new().with_user_agent_suffix("my-app");
```
