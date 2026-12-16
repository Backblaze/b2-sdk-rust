#[test]
fn r1_documents_current_credential_tests() {
    for doc in [
        include_str!("../docs/product-specs/features/client-simulator/spec.md"),
        include_str!("../docs/exec-plans/active/client-simulator/plan.md"),
    ] {
        for name in [
            "configured_simulator_authorization_wire_response",
            "simulator_rejects_swapped_basic_credentials",
            "configured_simulator_client_checks_credential_order",
        ] {
            assert!(doc.contains(&format!("`{name}`")), "missing {name}");
        }
        assert!(!doc.contains("`client_authorizes_against_simulator`"));
        assert!(!doc.contains("`configured_simulator_rejects_swapped_basic_credentials`"));
    }
}
