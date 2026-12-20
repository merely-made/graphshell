use graphshell_endpoint::wit::bindings::{Handler, Session};
use graphshell_endpoint::wit::testkit::{CALLS_BEFORE_REVOCATION, CountdownGate, FixtureEndpoint};
use graphshell_endpoint::wit::{Failure, Notice, WitServer};
use js_sys::{Array, BigInt, Object, Reflect, Uint8Array};
use wasm_bindgen::prelude::*;

mod fetch_gate;
mod memory_cap;
#[path = "../../../../crates/script/document-host/src/net.rs"]
#[allow(dead_code)]
mod net;

fn variant(tag: &str, val: Option<JsValue>) -> JsValue {
    let object = Object::new();
    let _ = Reflect::set(&object, &"tag".into(), &tag.into());
    if let Some(val) = val {
        let _ = Reflect::set(&object, &"val".into(), &val);
    }
    object.into()
}

fn failure(failure: Failure) -> JsValue {
    match failure {
        Failure::Revoked => variant("revoked", None),
        Failure::Expired => variant("expired", None),
        Failure::TooLarge(size) => variant("too-large", Some(BigInt::from(size).into())),
        Failure::Refused(why) => variant("refused", Some(why.into())),
        Failure::Malformed(why) => variant("malformed", Some(why.into())),
    }
}

fn notice(notice: Notice) -> JsValue {
    let object = Object::new();
    let _ = Reflect::set(&object, &"epoch".into(), &BigInt::from(notice.epoch).into());
    let _ = Reflect::set(&object, &"revision".into(), &BigInt::from(notice.revision).into());
    object.into()
}

#[wasm_bindgen]
pub struct FixtureHost {
    server: WitServer<FixtureEndpoint, CountdownGate>,
}

impl Default for FixtureHost {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl FixtureHost {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            server: WitServer::new(
                FixtureEndpoint::default(),
                CountdownGate::new(CALLS_BEFORE_REVOCATION),
            ),
        }
    }

    pub fn discover(&mut self) -> Result<Vec<u8>, JsValue> {
        self.server.discover().map_err(failure)
    }

    pub fn open(&mut self, request: Vec<u8>) -> Result<Array, JsValue> {
        let (session, opened) = self.server.open(request).map_err(failure)?;
        let pair = Array::new();
        pair.push(&Uint8Array::from(session.0.as_slice()));
        pair.push(&Uint8Array::from(opened.as_slice()));
        Ok(pair)
    }

    pub fn snapshot(&mut self, session: Vec<u8>, ask: Vec<u8>) -> Result<Vec<u8>, JsValue> {
        self.server.session_snapshot(&Session(session), ask).map_err(failure)
    }

    pub fn fetch(&mut self, session: Vec<u8>, address: Vec<u8>) -> Result<Vec<u8>, JsValue> {
        self.server.session_fetch(&Session(session), address).map_err(failure)
    }

    pub fn chunk(
        &mut self,
        session: Vec<u8>,
        address: Vec<u8>,
        offset: u64,
        length: u32,
    ) -> Result<Vec<u8>, JsValue> {
        self.server
            .session_chunk(&Session(session), address, offset, length)
            .map_err(failure)
    }

    pub fn resume(&mut self, session: Vec<u8>, request: Vec<u8>) -> Result<Vec<u8>, JsValue> {
        self.server
            .session_resume(&Session(session), request)
            .map_err(failure)
    }

    pub fn intent(&mut self, session: Vec<u8>, call: Vec<u8>) -> Result<Vec<u8>, JsValue> {
        self.server.session_intent(&Session(session), call).map_err(failure)
    }

    pub fn suspend(&mut self, session: Vec<u8>) -> Result<(), JsValue> {
        self.server.session_suspend(&Session(session)).map_err(failure)
    }

    #[wasm_bindgen(js_name = takeNotice)]
    pub fn take_notice(&mut self, session: Vec<u8>) -> JsValue {
        self.server
            .session_take_notice(&Session(session))
            .map_or(JsValue::UNDEFINED, notice)
    }

    #[wasm_bindgen(js_name = waitNotice)]
    pub fn wait_notice(&mut self, session: Vec<u8>) -> Result<JsValue, JsValue> {
        self.server
            .session_wait_notice(&Session(session))
            .map(notice)
            .map_err(failure)
    }

    #[wasm_bindgen(js_name = dropSession)]
    pub fn drop_session(&mut self, session: Vec<u8>) {
        self.server.drop_session(Session(session));
    }

    #[wasm_bindgen(js_name = closedSessions)]
    pub fn closed_sessions(&self) -> usize {
        self.server.gate.closed.len()
    }

    #[wasm_bindgen(js_name = openSessions)]
    pub fn open_sessions(&self) -> usize {
        self.server.open_sessions()
    }
}

#[wasm_bindgen]
pub struct FetchGate {
    gate: fetch_gate::FetchGate,
}

#[wasm_bindgen]
impl FetchGate {
    #[wasm_bindgen(constructor)]
    pub fn new(origins: Vec<String>, max_fetches_per_turn: u32) -> Self {
        Self { gate: fetch_gate::FetchGate::new(origins, max_fetches_per_turn) }
    }

    #[wasm_bindgen(js_name = beginTurn)]
    pub fn begin_turn(&mut self) {
        self.gate.begin_turn();
    }

    pub fn fetch(&mut self, url: &str) -> Result<JsValue, JsValue> {
        let response = self.gate.fetch(url).map_err(JsValue::from)?;
        let object = Object::new();
        let _ = Reflect::set(&object, &"status".into(), &response.status.into());
        let content_type = response.content_type.map_or(JsValue::UNDEFINED, JsValue::from);
        let _ = Reflect::set(&object, &"contentType".into(), &content_type);
        let _ = Reflect::set(&object, &"body".into(), &response.body.into());
        Ok(object.into())
    }
}

#[wasm_bindgen(js_name = limitMemory)]
pub fn limit_memory(module: &[u8], max_pages: u32) -> Result<Vec<u8>, JsValue> {
    memory_cap::limit_memory(module, u64::from(max_pages)).map_err(JsValue::from)
}
