#![cfg(all(feature = "i2p", feature = "test-identity"))]

mod common;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn i2p_invitation_limits_access_across_repeated_queries() {
    let fixture = transport::i2p::fixture::SamFixture::start().await;
    let sam = fixture.bridge().addr().to_string();
    tokio::task::spawn_blocking(move || {
        common::invited_reader("i2p", &["--sam", &sam], &["--sam", &sam]);
    })
    .await
    .unwrap();
    fixture.shutdown().await;
}
