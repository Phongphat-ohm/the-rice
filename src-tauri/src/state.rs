use rusqlite::Connection;
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

use crate::db::AppPaths;
use crate::domain::scale::{ManualScaleProvider, ScaleProvider};
use crate::security::auth::SessionUser;
use crate::sync::SyncStatusPayload;

pub struct AppState {
    pub db: Mutex<Connection>,
    pub session: Mutex<Option<SessionUser>>,
    pub paths: AppPaths,
    pub scale: Box<dyn ScaleProvider>,
    pub sync_notify: Arc<Notify>,
    pub sync_status: Arc<Mutex<SyncStatusPayload>>,
}

impl AppState {
    pub fn new(conn: Connection, paths: AppPaths) -> Self {
        Self {
            db: Mutex::new(conn),
            session: Mutex::new(None),
            paths,
            scale: Box::new(ManualScaleProvider),
            sync_notify: Arc::new(Notify::new()),
            sync_status: Arc::new(Mutex::new(SyncStatusPayload::default())),
        }
    }

    /// Wake the background sync worker immediately after a local write commits.
    pub fn notify_sync(&self) {
        self.sync_notify.notify_one();
    }
}
