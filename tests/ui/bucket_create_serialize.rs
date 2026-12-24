use backblaze::buckets::BucketCreate;
fn serialize(value: &BucketCreate) {
    let _ = serde_json::to_value(value);
}
fn main() {}
