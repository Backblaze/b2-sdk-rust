use backblaze::retry::{CallClass, RetryPolicy, run_finish, run_upload};
use backblaze::types::file::{FileVersion, ListFileNamesResponse};
use backblaze::types::upload::UploadUrlResponse;
use backblaze::{Error, ErrorKind};

fn check(error: &Error) {
    let _ = CallClass::Upload;
    let _ = RetryPolicy::default().upload_url_attempts;
    let _ = ErrorKind::NonReplayableUpload;
    let _ = error.is_lock_refusal();
}

fn main() {}
