use backblaze::encryption::SseCustomerKey;
fn main() {
    let key = SseCustomerKey::new([0; 32]);
    let _ = serde_json::to_string(&key);
}
