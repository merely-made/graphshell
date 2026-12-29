use std::sync::Mutex;
use std::time::Duration;

use chirograph::{
    CapabilityProfile, CarrierRequest, CarrierRequestBody, CarrierResponseBody,
    EndpointDescriptor, IntentInvocation, IntentResult, PortableCardV1, ProjectionRequest,
    ProjectionSnapshot, ProtocolVersion, ResourceRequest, ResourceResponse, SessionOpen,
};
use personae::{IdentityProvider, InMemoryProvider};

use super::*;
use crate::door::browser_carrier::{BrowserHostMessage, CHROMIUM_EXTENSION_ID};
use crate::door::resident_identity::test_support::FixedIdentity;
use graphshell_host::endpoint_catalog::ResidentEndpoint;
use graphshell_host::lifecycle::AdmittedEndpointContext;

struct CatalogFixtureEndpoint;

impl ResidentEndpoint for CatalogFixtureEndpoint {
    fn describe(&self) -> EndpointDescriptor {
        EndpointDescriptor {
            label: "Catalog fixture".to_string(),
            projections: Vec::new(),
        }
    }

    fn snapshot(&mut self, _: ProjectionRequest) -> Result<ProjectionSnapshot, chirograph::CarrierFailure> {
        Err("fixture has no projection".into())
    }

    fn resource(&mut self, _: ResourceRequest) -> Result<ResourceResponse, chirograph::CarrierFailure> {
        Err("fixture has no resources".into())
    }

    fn invoke(&mut self, _: IntentInvocation) -> Result<IntentResult, chirograph::CarrierFailure> {
        Err("fixture has no intents".into())
    }
}

#[tokio::test]
async fn admitted_browser_receives_resident_personal_sync_cards() {
    let identity = InMemoryProvider::from_seed([0x81; 32]);
    let personae = FixedIdentity::new(0x82);
    let launcher =
        BrowserLauncher::parse(&[format!("chrome-extension://{CHROMIUM_EXTENSION_ID}/")])
            .unwrap();
    let supplemental = crate::door::identity_endpoint::SupplementalCard {
        adapter: "graphshell.personal-sync".into(),
        source_id: "receipt-graph".into(),
        card: PortableCardV1 {
            title: "Personal graph sync".into(),
            values: Vec::new(),
            badges: vec!["Durable".into()],
            media: Vec::new(),
        },
        actions: Vec::new(),
    };
    let (host_stream, browser_stream) = tokio::io::duplex(64 * 1024);
    let (mut host_reader, mut host_writer) = tokio::io::split(host_stream);
    let (mut browser_reader, mut browser_writer) = tokio::io::split(browser_stream);

    let host = serve_identity_native_messages_with_cards(
        &identity,
        personae,
        launcher,
        &mut host_reader,
        &mut host_writer,
        60_000,
        DeviceSurface {
            cards: vec![supplemental],
            released_blobs: Vec::new(),
            decisions: Default::default(),
            blob_reader: None,
            clip_shelf: None,
            friend_writes: None,
        },
    );
    let browser = async {
        let challenge =
            match read_native_message_async::<_, BrowserHostMessage>(&mut browser_reader)
                .await
                .unwrap()
                .unwrap()
            {
                BrowserHostMessage::Challenge { challenge } => challenge,
                other => panic!("expected browser challenge, got {other:?}"),
            };
        write_native_message_async(
            &mut browser_writer,
            &BrowserMessage::Connect {
                schema: "mere.graphshell/browser-connect/v1".into(),
                host_nonce: challenge.host_nonce,
                client_nonce: base64::engine::general_purpose::URL_SAFE_NO_PAD
                    .encode([0x83; 32]),
            },
        )
        .await
        .unwrap();
        assert!(matches!(
            read_native_message_async::<_, BrowserHostMessage>(&mut browser_reader)
                .await
                .unwrap()
                .unwrap(),
            BrowserHostMessage::Connected { computer: Some(name), friend_writes: false, .. } if name == "study"
        ));
        // A caller which disregards the missing capability learns nothing about contacts.
        write_native_message_async(
            &mut browser_writer,
            &BrowserMessage::WriteFriend { id: 53, proof: "not a contact".into() },
        ).await.unwrap();
        assert!(matches!(
            read_native_message_async::<_, BrowserHostMessage>(&mut browser_reader).await.unwrap(),
            Some(BrowserHostMessage::FriendNotWritten { id: 53 })
        ));

        write_native_message_async(
            &mut browser_writer,
            &BrowserMessage::Request {
                request: CarrierRequest {
                    id: 1,
                    body: CarrierRequestBody::Open(Box::new(SessionOpen {
                        version: ProtocolVersion { major: 1, minor: 0 },
                        capabilities: CapabilityProfile::default(),
                    })),
                },
            },
        )
        .await
        .unwrap();
        let projection =
            match read_native_message_async::<_, BrowserHostMessage>(&mut browser_reader)
                .await
                .unwrap()
                .unwrap()
            {
                BrowserHostMessage::Response { response } => match response.body.unwrap() {
                    CarrierResponseBody::Opened(opened) => {
                        opened.descriptor.projections[0].request.clone()
                    },
                    other => panic!("expected opened response, got {other:?}"),
                },
                other => panic!("expected carrier response, got {other:?}"),
            };

        write_native_message_async(
            &mut browser_writer,
            &BrowserMessage::Request {
                request: CarrierRequest {
                    id: 2,
                    body: CarrierRequestBody::Snapshot(projection),
                },
            },
        )
        .await
        .unwrap();
        let message =
            read_native_message_async::<_, serde_json::Value>(&mut browser_reader)
                .await
                .unwrap()
                .unwrap();
        let snapshot = &message["response"]["body"]["Ok"]["Snapshot"];
        assert!(snapshot["scene"]["epoch"].is_u64(), "{message}");
        assert!(snapshot["scene"]["revision"].is_u64());
        assert!(snapshot["presentation"]["bindings"].is_array());
        let session =
            chirograph::ProjectionSession(snapshot["session"].as_str().unwrap().into());
        let resource: chirograph::ContentHash = snapshot["presentation"]["offers"]
            .as_object()
            .unwrap()
            .values()
            .flat_map(|offers| offers.as_array().unwrap())
            .find(|offer| offer["semantics"]["label"] == "Personal graph sync")
            .map(|offer| serde_json::from_value(offer["resource"].clone()).unwrap())
            .expect("admitted device scene includes personal sync");

        write_native_message_async(
            &mut browser_writer,
            &BrowserMessage::Request {
                request: CarrierRequest {
                    id: 3,
                    body: CarrierRequestBody::Resource(ResourceRequest {
                        session: session.clone(),
                        resource,
                    }),
                },
            },
        )
        .await
        .unwrap();
        let card = match read_native_message_async::<_, BrowserHostMessage>(&mut browser_reader)
            .await
            .unwrap()
            .unwrap()
        {
            BrowserHostMessage::Response { response } => match response.body.unwrap() {
                CarrierResponseBody::Resource(resource) => {
                    serde_json::from_slice::<PortableCardV1>(&resource.bytes).unwrap()
                },
                other => panic!("expected resource response, got {other:?}"),
            },
            other => panic!("expected carrier response, got {other:?}"),
        };

        write_native_message_async(
            &mut browser_writer,
            &BrowserMessage::Request {
                request: CarrierRequest {
                    id: 4,
                    body: CarrierRequestBody::Close,
                },
            },
        )
        .await
        .unwrap();
        assert!(matches!(
            read_native_message_async::<_, BrowserHostMessage>(&mut browser_reader)
                .await
                .unwrap()
                .unwrap(),
            BrowserHostMessage::Response {
                response: chirograph::CarrierResponse {
                    body: Ok(CarrierResponseBody::Closed),
                    ..
                }
            }
        ));
        card
    };

    let (summary, card) = tokio::join!(host, browser);
    assert_eq!(card.title, "Personal graph sync");
    assert!(summary.unwrap().is_some());
}

#[tokio::test]
async fn browser_route_opens_a_catalog_endpoint_only_after_admission() {
    let identity = InMemoryProvider::from_seed([0x91; 32]);
    let personae = FixedIdentity::new(0x92);
    let launcher =
        BrowserLauncher::parse(&[format!("chrome-extension://{CHROMIUM_EXTENSION_ID}/")])
            .unwrap();
    let seen = Arc::new(Mutex::new(None::<AdmittedEndpointContext>));
    let factory_seen = Arc::clone(&seen);
    let mut catalog = ResidentEndpointCatalog::new();
    catalog
        .register_erased("fixture", "Catalog fixture", move |context| {
            *factory_seen.lock().unwrap() = Some(context.clone());
            Ok(Box::new(CatalogFixtureEndpoint))
        })
        .unwrap();
    let route = ResidentEndpointRoute::new("fixture", Duration::from_millis(10)).unwrap();
    let (host_stream, browser_stream) = tokio::io::duplex(64 * 1024);
    let (mut host_reader, mut host_writer) = tokio::io::split(host_stream);
    let (mut browser_reader, mut browser_writer) = tokio::io::split(browser_stream);

    let host = serve_catalog_native_messages(
        &identity,
        personae,
        launcher,
        &mut host_reader,
        &mut host_writer,
        60_000,
        catalog,
        route,
    );
    let browser = async {
        let challenge =
            match read_native_message_async::<_, BrowserHostMessage>(&mut browser_reader)
                .await
                .unwrap()
                .unwrap()
            {
                BrowserHostMessage::Challenge { challenge } => challenge,
                other => panic!("expected browser challenge, got {other:?}"),
            };
        write_native_message_async(
            &mut browser_writer,
            &BrowserMessage::Connect {
                schema: "mere.graphshell/browser-connect/v1".into(),
                host_nonce: challenge.host_nonce,
                client_nonce: base64::engine::general_purpose::URL_SAFE_NO_PAD
                    .encode([0x93; 32]),
            },
        )
        .await
        .unwrap();
        let (session, subject) =
            match read_native_message_async::<_, BrowserHostMessage>(&mut browser_reader)
                .await
                .unwrap()
                .unwrap()
            {
                BrowserHostMessage::Connected {
                    session, subject, ..
                } => (session, subject),
                other => panic!("expected connected browser session, got {other:?}"),
            };
        let context = seen
            .lock()
            .unwrap()
            .clone()
            .expect("the host opened the catalog only after admission");
        assert_eq!(context.session().0, session);
        let subject: [u8; 32] = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(subject)
            .unwrap()
            .try_into()
            .unwrap();
        assert_eq!(context.subject(), subject);
        assert_eq!(subject, InMemoryProvider::from_seed([0x91; 32]).master_public_key().to_bytes());

        write_native_message_async(
            &mut browser_writer,
            &BrowserMessage::Request {
                request: CarrierRequest {
                    id: 1,
                    body: CarrierRequestBody::Open(Box::new(SessionOpen {
                        version: ProtocolVersion { major: 1, minor: 0 },
                        capabilities: CapabilityProfile::default(),
                    })),
                },
            },
        )
        .await
        .unwrap();
        match read_native_message_async::<_, BrowserHostMessage>(&mut browser_reader)
            .await
            .unwrap()
            .unwrap()
        {
            BrowserHostMessage::Response { response } => match response.body.unwrap() {
                CarrierResponseBody::Opened(opened) => {
                    assert_eq!(opened.descriptor.label, "Catalog fixture")
                },
                other => panic!("expected catalog endpoint descriptor, got {other:?}"),
            },
            other => panic!("expected carrier response, got {other:?}"),
        }

        write_native_message_async(
            &mut browser_writer,
            &BrowserMessage::Request {
                request: CarrierRequest {
                    id: 2,
                    body: CarrierRequestBody::Close,
                },
            },
        )
        .await
        .unwrap();
        assert!(matches!(
            read_native_message_async::<_, BrowserHostMessage>(&mut browser_reader)
                .await
                .unwrap()
                .unwrap(),
            BrowserHostMessage::Response {
                response: chirograph::CarrierResponse {
                    body: Ok(CarrierResponseBody::Closed),
                    ..
                }
            }
        ));
    };

    let (summary, ()) = tokio::join!(host, browser);
    assert!(summary.unwrap().is_some());
}
