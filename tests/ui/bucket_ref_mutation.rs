use backblaze::types::{BucketId, bucket::BucketRef};
fn mutate(reference: &mut BucketRef) {
    reference.id = BucketId::new("other").unwrap();
}
fn main() {}
