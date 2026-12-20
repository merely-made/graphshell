use std::{cell::RefCell, collections::VecDeque, rc::Rc, time::Duration};

use seiche::{PhysicsWorker, Transport};

fn clock() -> Duration {
    Duration::ZERO
}

struct Hub {
    worker: PhysicsWorker,
    inbox: VecDeque<Vec<u8>>,
}

#[derive(Clone)]
pub(crate) struct Loopback(Rc<RefCell<Hub>>);

impl Loopback {
    pub(crate) fn new() -> Self {
        Self(Rc::new(RefCell::new(Hub {
            worker: PhysicsWorker::new(clock),
            inbox: VecDeque::new(),
        })))
    }

    pub(crate) fn pump(&self) {
        let mut hub = self.0.borrow_mut();
        if let Some(update) = hub.worker.interval() {
            hub.inbox.push_back(update);
        }
    }

    pub(crate) fn transport(&self) -> Box<dyn Transport> {
        Box::new(self.clone())
    }
}

impl Transport for Loopback {
    fn send(&mut self, message: Vec<u8>) {
        let mut hub = self.0.borrow_mut();
        let replies = hub.worker.receive(&message).expect("a whole message");
        hub.inbox.extend(replies);
    }

    fn receive(&mut self) -> Option<Vec<u8>> {
        self.0.borrow_mut().inbox.pop_front()
    }
}
