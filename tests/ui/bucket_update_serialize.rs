use backblaze::buckets::BucketUpdate;
fn serialize(value: &BucketUpdate) {
    let _ = serde_json::to_value(value);
}
fn main() {}
