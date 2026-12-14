use backblaze::keys::CreateKeyOptions;
fn main() {
    let _ = CreateKeyOptions::builder(vec![]).with_bucket_ids(vec!["bucket-id"]);
}
