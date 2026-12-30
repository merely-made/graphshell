//! The same OS door as an app uses, with an ephemeral, test-only grant.
//! Never connect to the installed resident or use its launch credentials.
use djinn::door::{
    app_admission::AllowedAppRoutes,
    local_endpoint::LocalListener,
    server::{AdmittedApp, admit_from, connect, refuse},
};
use ostiary::{
    app_admission::{AppHello, AppId, AppRouteId},
    app_client::{AppClientError, AppConnection},
    channel::{answer_channel_open, read_channel_open, refuse_channel_open},
    declaration::{AppDeclaration, AppGrant, AppIdentity, IdentityBasis, NamePattern},
    frame::write_cbor_message_async,
    local_endpoint::{LocalStream, connect_local},
    route::ResidentEndpointRoute,
    wire::AppHostMessage,
};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::sync::mpsc;

pub type Socket = Box<dyn LocalStream>;
pub const DEADLINE: Duration = Duration::from_secs(20);
const APP: &str = "rpc-fixture";
const ROUTE: &str = "rpc-qualification";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Plain,
    Yamux,
}

fn hello(app: &str) -> AppHello {
    AppHello::for_route(AppId::new(app), AppRouteId::new(ROUTE).unwrap()).declaring(
        AppDeclaration {
            routes: vec![NamePattern::exact(ROUTE)],
            ..Default::default()
        },
    )
}

fn grants() -> (AllowedAppRoutes, AppHello) {
    let app = AppId::new(APP);
    let route = ResidentEndpointRoute::new(ROUTE, Duration::from_millis(50)).unwrap();
    let mut allowed = AllowedAppRoutes::new([(app.clone(), route)]);
    let mut grant = AppGrant::new(app);
    grant.routes.push(NamePattern::exact(ROUTE));
    let mut identity = AppIdentity {
        windows: None,
        linux: None,
        macos: None,
    };
    #[cfg(windows)]
    {
        identity.windows = Some(ostiary::declaration::WindowsAppIdentity {
            image: peer_facts::process_image(std::process::id()).unwrap(),
        });
    }
    let client = hello(APP);
    #[cfg(target_os = "linux")]
    let client = {
        use ostiary::app_admission::LaunchHandle;
        identity.linux = Some(ostiary::declaration::LinuxLaunch {
            executable: std::env::current_exe().unwrap().display().to_string(),
            args: vec![],
        });
        let mut secret = [0; 32];
        ostiary::wire::fill_nonce(&mut secret).unwrap();
        let handle = LaunchHandle::from_bytes(secret);
        allowed.begin_launch(handle.clone(), grant.app.clone());
        client.launched(handle)
    };
    grant.identity = Some(identity);
    allowed.grant_app(grant);
    (allowed, client)
}

fn check_identity(app: AdmittedApp) -> AppId {
    assert_eq!(app.app.as_str(), APP);
    assert_eq!(app.route.id(), ROUTE);
    assert!(app.authority.is_some());
    let peer = app.peer.expect("connected OS peer");
    #[cfg(windows)]
    {
        assert!(matches!(app.basis, IdentityBasis::WindowsImage { .. }));
        assert!(matches!(peer, peer_facts::Peer::Windows { pid, .. } if pid == std::process::id()));
    }
    #[cfg(target_os = "linux")]
    {
        assert!(matches!(app.basis, IdentityBasis::Launched));
        assert!(
            matches!(peer, peer_facts::Peer::Unix { pid: Some(pid), .. } if pid as u32 == std::process::id())
        );
    }
    app.app
}

pub async fn open(mode: Mode) -> (Socket, Socket) {
    tokio::time::timeout(DEADLINE, handshake(mode))
        .await
        .expect("admission timed out")
}

async fn handshake(mode: Mode) -> (Socket, Socket) {
    #[cfg(windows)]
    let path = format!(r"\\.\pipe\graphshell-{}", uuid::Uuid::new_v4());
    #[cfg(unix)]
    let dir = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    let path = dir.path().join("door").display().to_string();
    let listener = LocalListener::bind(&path, "service qualification")
        .await
        .unwrap();
    let (allowed, client) = grants();
    let (tx, mut rx) = mpsc::channel(1);
    let listening = tokio::spawn(listener.serve_with_peer(move |stream, peer| {
        let tx = tx.clone();
        async move {
            let _ = tx.send((stream, peer)).await;
        }
    }));
    let dial = |hello| async {
        AppConnection::open_over(connect_local(&path).await.unwrap(), hello).await
    };
    // A rejected app and a rejected channel must never enter RPC.
    for attempt in 0..3 {
        let request = if attempt == 0 {
            hello("ungranted")
        } else {
            client.clone()
        };
        let dialer = async {
            let answer = dial(request).await;
            if attempt == 0 {
                assert!(matches!(answer, Err(AppClientError::Admission(_))));
                return None;
            }
            let connection = answer.unwrap();
            assert!(!connection.session().is_empty());
            if attempt == 1 {
                let other = match mode {
                    Mode::Plain => Mode::Yamux,
                    Mode::Yamux => Mode::Plain,
                };
                assert!(connection.open_channel(other).await.is_err());
                None
            } else {
                Some(connection.open_channel(mode).await.unwrap())
            }
        };
        let accept = async {
            let (socket, peer) = rx.recv().await.unwrap();
            let (mut reader, mut writer) = tokio::io::split(socket);
            let app = match admit_from(&mut reader, peer, &allowed, |req, routes| routes.admit(req))
                .await
            {
                Ok(app) => app,
                Err(error) => {
                    assert_eq!(attempt, 0, "{error}");
                    refuse(&mut writer, &error).await.unwrap();
                    return None;
                },
            };
            assert_ne!(attempt, 0);
            let app = check_identity(app);
            let link = connect(&mut reader, &mut writer, &app)
                .await
                .unwrap()
                .unwrap();
            write_cbor_message_async(
                &mut writer,
                &AppHostMessage::<(), (), ()>::Connected {
                    app,
                    session: uuid::Uuid::from_bytes(link.shared_link).to_string(),
                },
            )
            .await
            .unwrap();
            let (id, open) = read_channel_open::<_, Mode>(&mut reader)
                .await
                .unwrap()
                .unwrap();
            if open != mode {
                assert_eq!(attempt, 1);
                refuse_channel_open(&mut writer, "unknown carrier")
                    .await
                    .unwrap();
                return None;
            }
            answer_channel_open(&mut writer, id).await.unwrap();
            Some(reader.unsplit(writer))
        };
        match tokio::join!(dialer, accept) {
            (Some(client), Some(server)) => {
                listening.abort();
                assert!(listening.await.unwrap_err().is_cancelled());
                return (client, server);
            },
            (None, None) => (),
            _ => panic!("admission disagreed"),
        }
    }
    panic!("valid channel refused")
}
