use backblaze::encryption::SseCustomerKey;
fn main() {
    let key = SseCustomerKey::new([0; 32]);
    let _ = format!("{key}");
}
