use backblaze::ClientOptions;
use backblaze::files::delete::BypassGovernance;
fn main() {
    let _ = ClientOptions::new().with_bypass_governance(BypassGovernance);
}
