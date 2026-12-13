use std::collections::HashMap;
use std::sync::RwLock;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncNotification {
    pub mill_id: Uuid,
    pub latest_seq: i64,
    pub origin_device_id: String,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Default)]
pub struct SyncBroadcaster {
    channels: RwLock<HashMap<Uuid, broadcast::Sender<SyncNotification>>>,
}

impl SyncBroadcaster {
    pub fn new() -> Self {
        Self {
            channels: RwLock::new(HashMap::new()),
        }
    }

    pub fn subscribe(&self, mill_id: Uuid) -> broadcast::Receiver<SyncNotification> {
        {
            let read = self.channels.read().expect("broadcaster lock poisoned");
            if let Some(tx) = read.get(&mill_id) {
                return tx.subscribe();
            }
        }
        let mut write = self.channels.write().expect("broadcaster lock poisoned");
        let tx = write
            .entry(mill_id)
            .or_insert_with(|| broadcast::channel(256).0);
        tx.subscribe()
    }

    pub fn notify(&self, mill_id: Uuid, latest_seq: i64, origin_device_id: impl Into<String>) {
        let notif = SyncNotification {
            mill_id,
            latest_seq,
            origin_device_id: origin_device_id.into(),
            timestamp: Utc::now(),
        };
        let read = self.channels.read().expect("broadcaster lock poisoned");
        if let Some(tx) = read.get(&mill_id) {
            let _ = tx.send(notif);
        }
    }
}
