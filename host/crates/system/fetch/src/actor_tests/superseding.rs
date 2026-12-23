use super::*;
use std::pin::pin;
use std::task::{Context, Wake as TaskWake, Waker};

struct GivesBackItsSlot(Mutex<Option<Slot>>);

impl TaskWake for GivesBackItsSlot {
    fn wake(self: Arc<Self>) {
        self.0.lock().unwrap().take();
    }
}

#[test]
fn a_newer_page_is_placed_before_the_page_it_replaces_is_told_to_stop() {
    let (actor, _updates) = actor(bounded(1, 0, WAIT));
    let Admission::Job(mut old) = actor
        .shared
        .admit(page(17, "http://127.0.0.1/old".into()), &actor.out)
    else {
        panic!("an idle actor admits a page");
    };
    let slot = Arc::new(GivesBackItsSlot(Mutex::new(old.slot.take())));
    let waker = Waker::from(slot.clone());
    let mut stop = old.completion.stop.subscribe();
    let mut stopping = pin!(stop.wait_for(|stopped| *stopped));
    assert!(
        stopping
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );

    let newer = actor
        .shared
        .admit(page(17, "http://127.0.0.1/newer".into()), &actor.out);

    assert!(matches!(newer, Admission::Rejected));
    assert!(slot.0.lock().unwrap().is_none());
}
