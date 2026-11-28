use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::orchestration::event::StoredEvent;
use crate::orchestration::ids::{ThreadID, TurnItemID};
use crate::orchestration::output_hub::CommandOutputFrame;

#[derive(Debug, Clone)]
pub enum OrchestrationNotification {
    EventsCommitted {
        thread_id: ThreadID,
        sequence: u64,
        events: Vec<StoredEvent>,
    },
    ProjectionUpdated {
        thread_id: ThreadID,
        sequence: u64,
    },
    CommandOutput {
        thread_id: ThreadID,
        item_id: TurnItemID,
        frame: CommandOutputFrame,
    },
}

pub struct Subscription<T> {
    id: u64,
    rx: Receiver<T>,
    unsubscribe: Option<Box<dyn FnOnce() + Send>>,
}

impl<T> Subscription<T> {
    pub fn new(id: u64, rx: Receiver<T>, unsubscribe: Box<dyn FnOnce() + Send>) -> Self {
        Self {
            id,
            rx,
            unsubscribe: Some(unsubscribe),
        }
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn try_recv(&self) -> Result<T, TryRecvError> {
        self.rx.try_recv()
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Result<T, mpsc::RecvTimeoutError> {
        self.rx.recv_timeout(timeout)
    }

    pub fn drain(&self) -> Vec<T> {
        let mut items = Vec::new();
        while let Ok(item) = self.rx.try_recv() {
            items.push(item);
        }
        items
    }
}

impl<T> Drop for Subscription<T> {
    fn drop(&mut self) {
        if let Some(unsub) = self.unsubscribe.take() {
            unsub();
        }
    }
}

/// Thread-safe fan-out broadcast channel backed by `std::sync::mpsc`.
/// Dead receivers are pruned automatically on publish and on `Subscription::drop`.
pub struct BroadcastBus<T: Clone + Send + 'static> {
    next_id: AtomicU64,
    subscribers: Arc<Mutex<Vec<(u64, Sender<T>)>>>,
}

impl<T: Clone + Send + 'static> Default for BroadcastBus<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone + Send + 'static> BroadcastBus<T> {
    pub fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            subscribers: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn subscribe(&self) -> Subscription<T> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        {
            let mut guard = self.subscribers.lock().unwrap_or_else(|e| e.into_inner());
            guard.push((id, tx));
        }
        let subs = Arc::clone(&self.subscribers);
        Subscription::new(
            id,
            rx,
            Box::new(move || {
                let mut guard = subs.lock().unwrap_or_else(|e| e.into_inner());
                guard.retain(|(sub_id, _)| *sub_id != id);
            }),
        )
    }

    pub fn publish(&self, item: T) {
        let mut guard = self.subscribers.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|(_, tx)| tx.send(item.clone()).is_ok());
    }

    pub fn subscriber_count(&self) -> usize {
        self.subscribers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }
}

pub struct EventBus {
    inner: BroadcastBus<OrchestrationNotification>,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl EventBus {
    pub fn new() -> Self {
        Self {
            inner: BroadcastBus::new(),
        }
    }

    pub fn subscribe(&self) -> Subscription<OrchestrationNotification> {
        self.inner.subscribe()
    }

    pub fn publish(&self, notif: OrchestrationNotification) {
        self.inner.publish(notif);
    }

    pub fn subscriber_count(&self) -> usize {
        self.inner.subscriber_count()
    }
}
