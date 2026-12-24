use super::persist_file;
use std::io::Write;

const VERSION_ONE_DOCUMENT: &str = r#"{
    "version": 1,
    "applicationKeyId": "key-a",
    "accountId": "synthetic-account",
    "authorizationToken": "quote\" slash\\ café",
    "apiUrl": "https://api000.backblazeb2.com",
    "downloadUrl": "https://f000.backblazeb2.com",
    "s3ApiUrl": "https://s3.us-west-000.backblazeb2.com",
    "recommendedPartSize": 100000000,
    "absoluteMinimumPartSize": 5000000,
    "allowed": {"buckets": null, "capabilities": ["listBuckets"], "namePrefix": null},
    "applicationKeyExpirationTimestamp": null
}"#;

#[test]
fn version_one_session_file_loads() {
    use super::SessionStore;

    let dir = super::tests::private_temp_dir();
    let path = dir.path().join("session.json");
    let mut file = super::create_private_temp_file(dir.path()).unwrap();
    file.write_all(VERSION_ONE_DOCUMENT.as_bytes()).unwrap();
    persist_file(file, &path).unwrap();

    let loaded = super::FileStore::new(path).load("key-a").unwrap().unwrap();
    assert_eq!(loaded.account_id.as_str(), "synthetic-account");
    assert_eq!(loaded.authorization_token.expose(), r#"quote" slash\ café"#);
    assert_eq!(loaded.recommended_part_size, 100_000_000);
}

#[test]
fn saved_session_matches_version_one_json() {
    use super::SessionStore;

    let dir = super::tests::private_temp_dir();
    let path = dir.path().join("session.json");
    super::FileStore::new(&path)
        .save(&synthetic_session("key-a", r#"quote" slash\ café"#))
        .unwrap();

    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let expected: serde_json::Value = serde_json::from_str(VERSION_ONE_DOCUMENT).unwrap();
    // A parsed comparison cannot see duplicate keys. The writer test checks the raw text.
    assert_eq!(saved, expected);
}

#[test]
fn duplicate_token_key_is_an_invalid_cache_entry() {
    use super::SessionStore;

    let dir = super::tests::private_temp_dir();
    let path = dir.path().join("session.json");
    let document = VERSION_ONE_DOCUMENT.replacen(
        r#""authorizationToken":"#,
        r#""authorizationToken":"earlier-token","authorizationToken":"#,
        1,
    );
    let mut file = super::create_private_temp_file(dir.path()).unwrap();
    file.write_all(document.as_bytes()).unwrap();
    persist_file(file, &path).unwrap();

    // Invalid cache entries cause Client::new to authorize again.
    let store = super::FileStore::new(path);
    assert!(matches!(
        store.load("key-a"),
        Err(super::SessionStoreError::Invalid(reason)) if reason == "incomplete document"
    ));
}

#[test]
fn windows_persistence_replaces_the_destination_contents() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("session");
    std::fs::write(&path, b"old").unwrap();
    let mut temp = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
    temp.write_all(b"new").unwrap();
    super::persist_file_windows(temp, &path).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"new");
}

#[test]
fn windows_sharing_violation_stops_at_the_deadline() {
    use std::time::{Duration, Instant};
    let now = Instant::now();
    for code in [32, 33] {
        let err = std::io::Error::from_raw_os_error(code);
        assert!(super::retryable_windows_sharing_violation(
            &err,
            now,
            now + Duration::from_secs(1)
        ));
        assert!(!super::retryable_windows_sharing_violation(&err, now, now));
        assert!(!super::retryable_windows_sharing_violation(
            &err,
            now + Duration::from_secs(1),
            now
        ));
    }
}

#[test]
fn windows_persistence_returns_an_unrelated_error_on_the_first_attempt() {
    let mut attempts = 0;
    let error = super::retry_windows_sharing_violation(|| {
        attempts += 1;
        assert_eq!(
            attempts, 1,
            "ordinary access denied must be returned immediately"
        );
        Err(std::io::Error::from_raw_os_error(5))
    })
    .unwrap_err();
    assert_eq!(error.raw_os_error(), Some(5));
}

#[cfg(unix)]
#[test]
fn path_based_directory_mode_restoration_checks_file_type() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("ordinary-file");
    std::fs::write(&file, b"").unwrap();
    let err = super::restore_parent_mode_at_path(&file).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    // Exercise the chmod operation that this OS actually uses. Linux uses a
    // procfs descriptor because rustix rejects chmodat(SYMLINK_NOFOLLOW) there.
    super::restore_unreadable_parent_mode(dir.path()).unwrap();
    assert_eq!(
        dir.path().metadata().unwrap().permissions().mode() & 0o777,
        0o700
    );
}

fn synthetic_session(key: &str, token: &str) -> super::StoredSession {
    serde_json::from_value(serde_json::json!({
        "applicationKeyId": key, "accountId": "synthetic-account", "authorizationToken": token,
        "apiUrl": "https://api000.backblazeb2.com", "downloadUrl": "https://f000.backblazeb2.com",
        "s3ApiUrl": "https://s3.us-west-000.backblazeb2.com", "recommendedPartSize": 100000000,
        "absoluteMinimumPartSize": 5000000, "allowed": {"buckets": null, "capabilities": ["listBuckets"], "namePrefix": null}
    })).unwrap()
}

#[test]
fn subprocess_replaces_cache_helper() {
    use super::SessionStore;
    let Some(path) = std::env::var_os("B2_SDK_TEST_REPLACE_CACHE") else {
        return;
    };
    super::FileStore::new(path)
        .save(&synthetic_session("key-b", "token-b"))
        .unwrap();
}

#[test]
fn separate_process_replacement_interleaves_with_keyed_clear() {
    use super::SessionStore;
    let dir = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let path = dir.path().join("session.json");
    let store = super::FileStore::new(&path);
    store.save(&synthetic_session("key-a", "token-a")).unwrap();
    let replace_in_process = || {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "auth::store::persistence_tests::subprocess_replaces_cache_helper",
                "--nocapture",
            ])
            .env("B2_SDK_TEST_REPLACE_CACHE", &path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "writer subprocess failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let other = super::FileStore::new(&path);
        assert_eq!(
            other
                .load("key-b")
                .unwrap()
                .unwrap()
                .authorization_token
                .expose(),
            "token-b"
        );
        assert!(
            other.load("key-a").unwrap().is_none(),
            "a wrong-key session is never adopted"
        );
    };
    // A has checked key-a, then a distinct process atomically writes key-b before A removes.
    store.clear_locked("key-a", replace_in_process).unwrap();
    assert!(store.load("key-a").unwrap().is_none());
    assert!(
        store.load("key-b").unwrap().is_none(),
        "documented race is a cache miss"
    );
    // A fresh replacement from another process is retained when clearing the wrong key.
    replace_in_process();
    store.clear("key-a").unwrap();
    assert_eq!(
        store
            .load("key-b")
            .unwrap()
            .unwrap()
            .authorization_token
            .expose(),
        "token-b"
    );
    store.clear("key-b").unwrap();
    store.clear("key-b").unwrap();
    assert!(store.load("key-b").unwrap().is_none());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        replace_in_process();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(matches!(
            store.clear("key-b"),
            Err(super::SessionStoreError::Io(_))
        ));
        assert!(path.exists());
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}

#[test]
fn keyed_clear_succeeds_if_another_writer_removed_the_checked_file() {
    use super::SessionStore;
    let dir = super::tests::private_temp_dir();
    let path = dir.path().join("session.json");
    let store = super::FileStore::new(&path);
    store.save(&synthetic_session("key-a", "token-a")).unwrap();
    store
        .clear_locked("key-a", || std::fs::remove_file(&path).unwrap())
        .unwrap();
    assert!(!path.exists());
}

#[test]
fn keyed_clear_reports_remove_failure() {
    use super::SessionStore;
    let dir = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let path = dir.path().join("session.json");
    let store = super::FileStore::new(&path);
    store.save(&synthetic_session("key-a", "token-a")).unwrap();
    // Replace the checked file with a directory before remove_file; this fails on Unix and Windows.
    let result = store.clear_locked("key-a", || {
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
    });
    assert!(matches!(result, Err(super::SessionStoreError::Io(_))));
    assert!(path.is_dir());
}

#[test]
fn failed_replacement_removes_the_temporary_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut temp = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
    temp.write_all(b"synthetic").unwrap();
    let temporary_path = temp.path().to_owned();
    assert!(persist_file(temp, dir.path()).is_err());
    assert!(!temporary_path.exists());
    assert!(dir.path().is_dir());
}
