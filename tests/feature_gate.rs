#![cfg(not(feature = "unstable-data-plane"))]
#[test]
fn data_plane_is_unavailable_without_opt_in() {
    trybuild::TestCases::new().compile_fail("tests/ui/unstable_data_plane.rs");
}

#[test]
fn data_plane_details_are_unavailable_without_opt_in() {
    trybuild::TestCases::new().compile_fail("tests/ui/data_plane_details.rs");
}

#[test]
fn production_build_cannot_enable_any_host_override() {
    use std::process::Command;

    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir(project.path().join("src")).unwrap();
    let sdk = env!("CARGO_MANIFEST_DIR").replace('\\', "/");
    std::fs::write(
        project.path().join("Cargo.toml"),
        format!(
            "[package]\nname = \"host-override-compile-check\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[dependencies]\nbackblaze = {{ path = \"{sdk}\", default-features = false }}\n"
        ),
    )
    .unwrap();
    std::fs::write(
        project.path().join("src/main.rs"),
        "fn main() { let _ = backblaze::ClientOptions::new().with_danger_accept_any_host(); }",
    )
    .unwrap();
    let output = Command::new("cargo")
        .args(["check", "--release", "--offline", "--quiet"])
        .current_dir(project.path())
        .env("CARGO_TARGET_DIR", project.path().join("target"))
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "release build unexpectedly exposes override"
    );
    assert!(
        errors.contains("no method named `with_danger_accept_any_host`"),
        "{errors}"
    );
}

#[test]
fn production_danger_variant_keeps_strict_host_validation() {
    use std::process::Command;
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir(project.path().join("src")).unwrap();
    let sdk = env!("CARGO_MANIFEST_DIR").replace('\\', "/");
    std::fs::write(project.path().join("Cargo.toml"), format!(
        "[package]\nname = \"host-policy-release-check\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[dependencies]\nbackblaze = {{ path = \"{sdk}\", default-features = false, features = [\"reqwest-backend\"] }}\nhttp = \"1\"\nbytes = \"1\"\n"
    )).unwrap();
    std::fs::write(project.path().join("src/main.rs"), r#"
use backblaze::transport::{HostPolicy, HttpTransport, ReqwestTransport};
use std::future::Future;
use std::task::{Context, Poll, Waker};
fn main() {
    let transport = ReqwestTransport::new(HostPolicy::Danger).unwrap();
    let request = http::Request::get("http://disallowed.invalid/").body(bytes::Bytes::new()).unwrap();
    let mut future = Box::pin(transport.execute(request));
    assert!(matches!(future.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Err(_))));
}
"#).unwrap();
    let output = Command::new("cargo")
        .args(["run", "--release", "--offline", "--quiet"])
        .current_dir(project.path())
        .env("CARGO_TARGET_DIR", project.path().join("target"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
