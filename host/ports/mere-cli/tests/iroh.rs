#![cfg(all(feature = "iroh", feature = "test-identity"))]

mod common;

#[test]
fn iroh_invitation_limits_access_across_repeated_queries() {
    common::invited_reader("iroh", &[], &[]);
}
