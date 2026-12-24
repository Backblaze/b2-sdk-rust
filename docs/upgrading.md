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
