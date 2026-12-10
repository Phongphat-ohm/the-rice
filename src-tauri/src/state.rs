use rusqlite::Connection;
use std::sync::Mutex;

use crate::db::AppPaths;
use crate::domain::scale::{ManualScaleProvider, ScaleProvider};
use crate::security::auth::SessionUser;

pub struct AppState {
    pub db: Mutex<Connection>,
    pub session: Mutex<Option<SessionUser>>,
    pub paths: AppPaths,
    pub scale: Box<dyn ScaleProvider>,
}

impl AppState {
    pub fn new(conn: Connection, paths: AppPaths) -> Self {
        Self {
            db: Mutex::new(conn),
            session: Mutex::new(None),
            paths,
            scale: Box::new(ManualScaleProvider),
        }
    }
}
