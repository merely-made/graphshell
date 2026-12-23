use eidetic::MemoryBackend;
use netfetcher::{CookieStore as _, SameSiteContext};
use url::Url;

use super::*;

const HOST: &str = "twins.test.invalid";

struct Session {
    jar: InMemoryCookieJar,
    shadow: HashMap<CookieKey, SavedCookie>,
    persona: PersonaId,
}

impl Session {
    fn start(store: &mut MemoryBackend) -> Self {
        let mut session = Self {
            jar: InMemoryCookieJar::new(),
            shadow: HashMap::new(),
            persona: PersonaId::default_persona(),
        };
        load_jar(&session.jar, &mut session.shadow, store, session.persona);
        session
    }

    fn set(&self, cookie: &str) {
        self.jar.set_cookie(&site(), cookie);
    }

    fn sent(&self) -> Vec<String> {
        self.jar.cookies_for(&site(), SameSiteContext::same_site())
    }

    fn save(&mut self, store: &mut MemoryBackend) {
        assert!(save_jar(&self.jar, &mut self.shadow, store, self.persona));
    }
}

fn site() -> Url {
    Url::parse(&format!("https://{HOST}/")).unwrap()
}

fn blob_keys(store: &MemoryBackend) -> Vec<String> {
    pollster::block_on(store.list("cookies/")).unwrap()
}

#[test]
fn a_host_only_and_a_domain_cookie_of_one_name_are_saved_apart() {
    let mut store = MemoryBackend::default();
    let mut session = Session::start(&mut store);
    session.set("sid=first");
    session.set(&format!("sid=shared; Domain={HOST}"));
    session.set("sid=newest");
    session.save(&mut store);

    let mut session = Session::start(&mut store);
    assert_eq!(session.sent(), ["sid=newest", "sid=shared"]);
    session.set("sid=; Max-Age=0");
    session.save(&mut store);

    assert_eq!(Session::start(&mut store).sent(), ["sid=shared"]);
}

#[test]
fn cookies_of_one_name_are_sent_in_the_order_they_were_set() {
    let mut store = MemoryBackend::default();
    let mut session = Session::start(&mut store);
    session.set("sid=host");
    session.set(&format!("sid=domain; Domain={HOST}"));
    session.save(&mut store);

    let mut session = Session::start(&mut store);
    assert_eq!(session.sent(), ["sid=host", "sid=domain"]);
    session.set("sid=; Max-Age=0");
    session.set("sid=again");
    session.save(&mut store);

    let mut session = Session::start(&mut store);
    assert_eq!(session.sent(), ["sid=domain", "sid=again"]);
    session.set(&format!("sid=changed; Domain={HOST}"));
    session.save(&mut store);

    assert_eq!(
        Session::start(&mut store).sent(),
        ["sid=changed", "sid=again"]
    );
}

#[test]
fn a_cookie_saved_without_its_place_still_loads() {
    let mut store = MemoryBackend::default();
    let mut session = Session::start(&mut store);
    session.set("sid=kept");
    session.save(&mut store);
    let key = blob_keys(&store).remove(0);
    let bytes = pollster::block_on(store.get(&key)).unwrap().unwrap();
    let mut saved: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    saved.as_object_mut().unwrap().remove("place").unwrap();
    pollster::block_on(store.put(&key, saved.to_string().as_bytes())).unwrap();

    assert_eq!(Session::start(&mut store).sent(), ["sid=kept"]);
}

#[test]
fn a_cookie_saved_under_the_earlier_key_is_updated_and_deleted_there() {
    let persona = PersonaId::default_persona();
    let hex: String = format!("{HOST}\u{0}/\u{0}sid")
        .bytes()
        .map(|b| format!("{b:02x}"))
        .collect();
    let earlier = format!("{}{hex}", cookie_prefix(persona));
    let mut store = MemoryBackend::default();
    let mut session = Session::start(&mut store);
    session.set("sid=old");
    session.save(&mut store);
    let bytes = pollster::block_on(store.get(&blob_keys(&store)[0])).unwrap();
    let mut store = MemoryBackend::default();
    pollster::block_on(store.put(&earlier, &bytes.unwrap())).unwrap();

    let mut session = Session::start(&mut store);
    assert_eq!(session.sent(), ["sid=old"]);
    session.set("sid=new");
    session.save(&mut store);
    assert_eq!(blob_keys(&store), [earlier]);

    let mut session = Session::start(&mut store);
    assert_eq!(session.sent(), ["sid=new"]);
    session.set("sid=; Max-Age=0");
    session.save(&mut store);
    assert!(blob_keys(&store).is_empty());
}
