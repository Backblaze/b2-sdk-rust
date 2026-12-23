use backblaze::buckets::default_lock::RetentionUpdate;
fn serialize(value: &RetentionUpdate) {
    let _ = serde_json::to_value(value);
}
fn main() {}
