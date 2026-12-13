//! Cloud sync server for The Rice. Phase 2 ships the authoritative PostgreSQL
//! schema only; the Axum HTTP surface arrives in Phase 3.

pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
