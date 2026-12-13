use std::convert::Infallible;
use std::time::Duration;

use axum::{
    extract::State,
    response::sse::{Event, KeepAlive, Sse},
};
use futures_core::Stream;
use serde_json::json;
use tokio::sync::broadcast::error::RecvError;
use tokio_stream::wrappers::ReceiverStream;

use crate::error::ServerResult;
use crate::middleware::auth::SseAuthContext;
use crate::services::sync_engine::get_latest_seq;
use crate::state::AppState;

pub async fn sync_stream(
    State(state): State<AppState>,
    SseAuthContext(auth): SseAuthContext,
) -> ServerResult<Sse<impl Stream<Item = Result<Event, Infallible>>>> {
    let latest_seq = get_latest_seq(&state.pool, auth.mill_id).await?;
    let mut rx = state.broadcaster.subscribe(auth.mill_id);
    let mill_id = auth.mill_id;

    let (tx, mpsc_rx) = tokio::sync::mpsc::channel::<Result<Event, Infallible>>(64);

    tokio::spawn(async move {
        let initial = json!({
            "mill_id": mill_id,
            "latest_seq": latest_seq,
        });
        if tx
            .send(Ok(Event::default()
                .event("connected")
                .data(initial.to_string())))
            .await
            .is_err()
        {
            return;
        }

        loop {
            match rx.recv().await {
                Ok(notif) => {
                    let payload = serde_json::to_string(&notif).unwrap_or_else(|_| "{}".into());
                    if tx
                        .send(Ok(Event::default().event("sync_update").data(payload)))
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
                Err(RecvError::Lagged(skipped)) => {
                    let payload = json!({
                        "mill_id": mill_id,
                        "skipped": skipped,
                    })
                    .to_string();
                    if tx
                        .send(Ok(Event::default().event("resync").data(payload)))
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
                Err(RecvError::Closed) => break,
            }
        }
    });

    let stream = ReceiverStream::new(mpsc_rx);
    Ok(Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(20))
            .text("heartbeat"),
    ))
}
