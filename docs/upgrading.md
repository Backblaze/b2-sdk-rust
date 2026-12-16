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
