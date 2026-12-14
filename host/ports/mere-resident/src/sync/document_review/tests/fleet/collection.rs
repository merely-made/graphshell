// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! Separate from signed review. Only endpoint tickets and the expected
//! content digest travel over the controller. The selected archive must
//! arrive over the direct session, not a shared directory or stdin.
use super::{receive, send};
use eidetic::{
    Hash, ManifestId, MemoryBackend, Store,
    custody::{CustodyScope, replicate_scoped_bundle},
};
use muniment::DirectoryBackend;
use pandect::document::disclose::verify_public;
use std::{collections::BTreeMap, net::IpAddr, path::PathBuf};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use transport::{Alpn, IrohTransport, PeerAddr, Transport};

const LIMIT: usize = 128 * 1024;
const ALPN: &str = "mere/qualification/collection/1";

async fn inspect(store: &mut DirectoryBackend, root: ManifestId) {
    let c = verify_public(store, root, Default::default(), &|_| Ok(()))
        .await
        .unwrap();
    assert_eq!(
        c.working.parts[&c.working.entry].bytes,
        b"# Field note\r\nA green leaf in December.\r\n"
    );
    let clip = eidetic::bundle::verify_bundle_closure(
        store,
        &mut eidetic::NoFetcher,
        None,
        c.dependencies["clip"],
        Default::default(),
        &|_| Ok(()),
    )
    .await
    .unwrap();
    for marker in [
        "<svg ",
        "TextQuoteSelector",
        "<urn:attributedTo> <urn:writer>",
        "https://example.invalid/leaf",
    ] {
        assert!(clip.members.iter().any(|m| {
            m.bytes
                .windows(marker.len())
                .any(|w| w == marker.as_bytes())
        }));
    }
    send("verified", root);
}

#[tokio::test]
#[ignore = "two physical participants; requires a disposable LAN and reviewed public fixture"]
async fn portable_collection_peer() {
    let var = |name: &str| std::env::var(format!("MERE_REVIEW_FLEET_{name}")).unwrap();
    let path = PathBuf::from(var("ROOT"));
    let role = var("ROLE");
    if role == "reopen" {
        let root: ManifestId = receive();
        inspect(&mut DirectoryBackend::open(&path).unwrap(), root).await;
        return;
    }
    assert!(matches!(role.as_str(), "send" | "receive"));
    let local: IpAddr = var("BIND").parse().unwrap();
    let remote: IpAddr = var("PEER").parse().unwrap();
    assert_ne!(local, remote);
    let mut key = [0; 32];
    getrandom::fill(&mut key).unwrap();
    let alpn = Alpn::new(ALPN);
    let node = IrohTransport::builder_from_seed_ref(&key)
        .lan_only(local)
        .alpns(vec![alpn.clone()])
        .bind()
        .await
        .unwrap();
    let check = |ticket: &str, ip: IpAddr| {
        let (peer, hints) = transport::decode_peer_ticket(ticket).unwrap();
        assert!(
            matches!(hints.as_slice(), [PeerAddr::Direct(addr)] if addr.ip() == ip && addr.port() != 0)
        );
        peer
    };
    let ticket = node.ticket().await.unwrap();
    check(&ticket, local);
    send("ticket", ticket);
    let ticket: String = receive();
    let peer = check(&ticket, remote);
    assert_eq!(node.add_peer_ticket(&ticket).await.unwrap(), peer);
    if role == "send" {
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() <= LIMIT);
        let digest = Hash::of(&bytes).to_hex();
        send("digest", &digest);
        let mut stream = node.connect(peer, alpn).await.unwrap();
        stream.write_u32(bytes.len() as u32).await.unwrap();
        stream.write_all(&bytes).await.unwrap();
        stream.flush().await.unwrap();
        assert_eq!(stream.read_u8().await.unwrap(), 1);
        send("delivered", digest);
    } else {
        let digest: String = receive();
        let mut conn = node.accept(alpn).await.unwrap();
        assert_eq!(conn.peer, Some(peer));
        let len = conn.stream.read_u32().await.unwrap() as usize;
        assert!(len <= LIMIT);
        let mut bytes = vec![0; len];
        conn.stream.read_exact(&mut bytes).await.unwrap();
        assert_eq!(Hash::of(&bytes).to_hex(), digest);
        let (root, records): (ManifestId, BTreeMap<String, Vec<u8>>) =
            serde_json::from_slice(&bytes).unwrap();
        let mut source = MemoryBackend::default();
        for (k, v) in &records {
            source.put(k, v).await.unwrap();
        }
        verify_public(&mut source, root, Default::default(), &|_| Ok(()))
            .await
            .unwrap();
        std::fs::create_dir(&path).unwrap();
        let mut db = DirectoryBackend::open(&path).unwrap();
        replicate_scoped_bundle(
            &mut source,
            None,
            &mut db,
            None,
            CustodyScope::Public,
            root,
            Default::default(),
            &|_| Ok(()),
        )
        .await
        .unwrap();
        assert_eq!(db.list("").await.unwrap().len(), records.len());
        inspect(&mut db, root).await;
        conn.stream.write_u8(1).await.unwrap();
        conn.stream.flush().await.unwrap();
        // Let the carrier deliver the acknowledgement while the controller
        // waits for the sender to observe it and grant shutdown.
        let stop = tokio::task::spawn_blocking(receive::<String>)
            .await
            .unwrap();
        assert_eq!(stop, "stop");
    }
    node.close().await.unwrap();
}
