use backblaze::encryption::SseCustomerKey;
use backblaze::ClientOptions;
fn main() {
    let _ = ClientOptions::new().with_sse_customer_key(SseCustomerKey::new([0; 32]));
}
