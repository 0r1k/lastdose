//! Keeps LastDose counters in sync between devices of one person.
//!
//! - `GET /api/lastdose/v1/state?server=ID&since=REVISION`: the history, or
//!   nothing new
//! - `POST /api/lastdose/v1/sync`: merges a history and returns the result
//!
//! Both need `Authorization: Bearer $LASTDOSE_TOKEN`.

mod store;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::{env, fs, io};

use axum::extract::{DefaultBodyLimit, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use jiff::Timestamp;
use lastdose_core::{History, Reply};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use store::Store;

const MIN_TOKEN: usize = 32;

struct App {
    store: Mutex<Store>,
    /// Comparing digests does not reveal how much of a guess was right.
    token: [u8; 32],
}

type Shared = Arc<App>;

fn digest(s: &str) -> [u8; 32] {
    Sha256::digest(s).into()
}

fn router(store: Store, token: &str) -> Router {
    let app = Arc::new(App { store: Mutex::new(store), token: digest(token) });
    let api = Router::new()
        .route("/v1/state", get(state))
        .route("/v1/sync", post(sync))
        .layer(DefaultBodyLimit::max(2 << 20))
        .layer(middleware::from_fn_with_state(app.clone(), authorize));
    Router::new()
        .nest("/api/lastdose", api)
        .route("/healthz", get(|| async { "ok" }))
        .with_state(app)
}

async fn authorize(State(app): State<Shared>, headers: HeaderMap, req: Request, next: Next) -> Response {
    let sent = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok()?.strip_prefix("Bearer "))
        .is_some_and(|t| digest(t) == app.token);
    if !sent {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut resp = next.run(req).await;
    resp.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    resp
}

fn reply(store: &Store, full: bool) -> Json<Reply> {
    let d = store.data();
    Json(Reply {
        server_id: d.server_id.clone(),
        revision: d.revision,
        now: Timestamp::now(),
        history: full.then(|| d.history.clone()),
    })
}

#[derive(Deserialize)]
struct Known {
    server: Option<String>,
    since: Option<u64>,
}

async fn state(State(app): State<Shared>, Query(known): Query<Known>) -> Json<Reply> {
    let store = app.store.lock().unwrap();
    let d = store.data();
    let current = known.server.as_ref() == Some(&d.server_id) && known.since == Some(d.revision);
    reply(&store, !current)
}

async fn sync(State(app): State<Shared>, Json(sent): Json<History>) -> Response {
    if let Err(e) = store::check(&sent, Timestamp::now()) {
        return (StatusCode::UNPROCESSABLE_ENTITY, e).into_response();
    }
    let mut store = app.store.lock().unwrap();
    if let Err(e) = store.merge(sent) {
        eprintln!("lastdose-server: cannot save: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    reply(&store, true).into_response()
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lastdose-server: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    let var = |name: &str, default: &str| env::var(name).unwrap_or_else(|_| default.into());
    let token = var("LASTDOSE_TOKEN", "");
    if token.len() < MIN_TOKEN {
        return Err(format!("LASTDOSE_TOKEN must have at least {MIN_TOKEN} characters"));
    }
    let addr: SocketAddr = var("LASTDOSE_ADDR", "127.0.0.1:24961").parse().map_err(|e| format!("LASTDOSE_ADDR: {e}"))?;
    let dir = PathBuf::from(var("LASTDOSE_DATA", "data"));
    let fail = |e: io::Error| format!("{}: {e}", dir.display());
    fs::create_dir_all(&dir).map_err(fail)?;
    let store = Store::open(&dir.join("history.json")).map_err(fail)?;

    let listener = tokio::net::TcpListener::bind(addr).await.map_err(|e| format!("{addr}: {e}"))?;
    println!("lastdose-server listens on {addr}");
    axum::serve(listener, router(store, &token))
        .with_graceful_shutdown(stopped())
        .await
        .map_err(|e| e.to_string())
}

/// Waits for `docker stop` or Ctrl+C.
async fn stopped() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate()).expect("SIGTERM can be handled");
    tokio::select! {
        _ = term.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use lastdose_core::{Ack, Event, EventKind};
    use tower::ServiceExt;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef";

    async fn call(app: &Router, method: &str, path: &str, token: &str, body: String) -> (StatusCode, Option<Reply>) {
        let req = Request::builder()
            .method(method)
            .uri(format!("/api/lastdose/v1/{path}"))
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let body = to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        (status, serde_json::from_slice(&body).ok())
    }

    fn history(time: Timestamp) -> History {
        let acks = vec![Ack { habit: "smoking".into(), start: time, badges: 1 }];
        History { events: vec![Event::new(time, "smoking", EventKind::Start)], acks }
    }

    fn json(h: &History) -> String {
        serde_json::to_string(h).unwrap()
    }

    #[tokio::test]
    async fn devices_share_one_history() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        let app = router(Store::open(&path).unwrap(), TOKEN);
        let first = history(Timestamp::now());

        let (status, reply) = call(&app, "POST", "sync", TOKEN, json(&first)).await;
        assert_eq!(status, StatusCode::OK);
        let reply = reply.unwrap();
        assert_eq!((reply.revision, reply.history), (1, Some(first.clone())));
        // The same data again is not a change.
        assert_eq!(call(&app, "POST", "sync", TOKEN, json(&first)).await.1.unwrap().revision, 1);

        // A restart keeps the data; a client that is up to date gets nothing.
        let app = router(Store::open(&path).unwrap(), TOKEN);
        let known = format!("state?server={}&since=1", reply.server_id);
        assert_eq!(call(&app, "GET", &known, TOKEN, String::new()).await.1.unwrap().history, None);
        for stale in ["state", "state?server=other&since=1"] {
            let got = call(&app, "GET", stale, TOKEN, String::new()).await.1.unwrap();
            assert_eq!(got.history, Some(first.clone()));
        }
    }

    #[tokio::test]
    async fn bad_requests_change_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let app = router(Store::open(&dir.path().join("history.json")).unwrap(), TOKEN);
        let now = Timestamp::now();
        for token in ["", "wrong"] {
            let got = call(&app, "POST", "sync", token, json(&history(now))).await;
            assert_eq!(got.0, StatusCode::UNAUTHORIZED);
        }
        let mut badge = history(now);
        badge.events[0].kind = EventKind::Badge;
        let mut name = history(now);
        name.events[0].habit = "../x".into();
        let future = history(now + jiff::SignedDuration::from_hours(1));
        for bad in [badge, name, future] {
            let got = call(&app, "POST", "sync", TOKEN, json(&bad)).await;
            assert_eq!(got.0, StatusCode::UNPROCESSABLE_ENTITY);
        }
        assert!(!call(&app, "POST", "sync", TOKEN, "{".into()).await.0.is_success());
        assert_eq!(call(&app, "GET", "state", TOKEN, String::new()).await.1.unwrap().revision, 0);
    }

    #[test]
    fn damaged_file_stops_the_server() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        fs::write(&path, "{").unwrap();
        assert!(Store::open(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{");
    }
}
