//! A fake experimentation service (TAS) on `127.0.0.1` that records every request and answers from a
//! script, and the remote configuration fetch built over it with in-memory edges.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use phonelink_engine::config::EngineConfig;
use phonelink_engine::edge::Edges;
use phonelink_engine::edge::testing::memory_edges;
use phonelink_engine::remote_config::RemoteConfig;
use serde_json::{Value, json};

use crate::support::auth_world::fake_dcg::Recorded;

/// A TAS endpoint nothing listens on: a fetch fails with a refused connection.
pub const CLOSED_ENDPOINT: &str = "http://127.0.0.1:9/tas";

/// A scripted answer.
#[derive(Debug, Clone)]
pub enum Reply {
    Respond {
        status: u16,
        etag: Option<String>,
        body: String,
    },
    /// Never answers.
    Hang,
}

impl Reply {
    pub fn ok(body: &Value) -> Self {
        Self::Respond { status: 200, etag: None, body: body.to_string() }
    }

    pub fn ok_with_etag(body: &Value, etag: &str) -> Self {
        Self::Respond { status: 200, etag: Some(etag.into()), body: body.to_string() }
    }

    pub fn status(status: u16) -> Self {
        Self::Respond { status, etag: None, body: String::new() }
    }
}

/// A response body serving `parameters` in the `YourPhone` config.
pub fn config_body(parameters: Value) -> Value {
    json!({
        "Features": [],
        "Flights": {},
        "Configs": [{ "Id": "YourPhone", "Parameters": parameters }],
        "ParameterGroups": [],
        "FlightingVersion": 36_143_458,
        "ImpressionId": "A2F6C5E3B6E3",
        "AssignmentContext": "a:1;b:2;",
    })
}

#[derive(Default)]
struct TasState {
    requests: Vec<Recorded>,
    script: VecDeque<Reply>,
}

pub struct FakeTas {
    /// The endpoint, `http://127.0.0.1:<port>/tas`.
    pub endpoint: String,
    /// The self-hosted endpoint, `http://127.0.0.1:<port>/self-hosted/tas`.
    pub self_hosted_endpoint: String,
    state: Arc<Mutex<TasState>>,
}

impl FakeTas {
    pub async fn start() -> Self {
        let state = Arc::new(Mutex::new(TasState::default()));
        let app = Router::new().fallback(handle).with_state(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        Self {
            endpoint: format!("http://{addr}/tas"),
            self_hosted_endpoint: format!("http://{addr}/self-hosted/tas"),
            state,
        }
    }

    /// Queues the next answers; an unscripted request gets `404`.
    pub fn script(&self, replies: impl IntoIterator<Item = Reply>) {
        self.state.lock().unwrap().script.extend(replies);
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.state.lock().unwrap().requests.clone()
    }

    pub fn count(&self) -> usize {
        self.state.lock().unwrap().requests.len()
    }
}

async fn handle(
    State(state): State<Arc<Mutex<TasState>>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let path = uri.path().trim_start_matches('/').to_string();
    let rec = Recorded {
        env: "Prod",
        method: method.to_string(),
        path: path.clone(),
        path_and_query: format!("/{path}{}", uri.query().map(|q| format!("?{q}")).unwrap_or_default()),
        headers: headers
            .iter()
            .map(|(k, v)| (k.as_str().to_ascii_lowercase(), v.to_str().unwrap_or("<non-ascii>").to_string()))
            .collect(),
        body: String::from_utf8(body.to_vec()).unwrap(),
    };

    let reply = {
        let mut st = state.lock().unwrap();
        st.requests.push(rec);
        st.script.pop_front().unwrap_or(Reply::status(404))
    };

    match reply {
        Reply::Respond { status, etag, body } => {
            let mut response = (StatusCode::from_u16(status).unwrap(), body).into_response();
            if let Some(etag) = etag {
                response.headers_mut().insert("etag", etag.parse().unwrap());
            }
            response
        }
        Reply::Hang => std::future::pending().await,
    }
}

/// The retry waits of [`World`]'s configuration, shortened from 2, 4 and 8 s.
pub const RETRY_DELAYS: [Duration; 3] =
    [Duration::from_millis(50), Duration::from_millis(100), Duration::from_millis(200)];
/// The fetch timeout of [`World`]'s configuration, shortened from 60 s.
pub const FETCH_TIMEOUT: Duration = Duration::from_millis(1500);
/// The refresh interval of [`World`]'s configuration, shortened from 720 min.
pub const REFRESH_INTERVAL: Duration = Duration::from_millis(400);

/// The fetch over a fake TAS, with in-memory edges and shortened timers (real sockets, real time).
pub struct World {
    pub tas: FakeTas,
    pub config: EngineConfig,
    pub edges: Edges,
}

impl World {
    pub async fn new() -> Self {
        let tas = FakeTas::start().await;
        let mut config = EngineConfig::default();
        config.remote_config.endpoint = tas.endpoint.clone();
        config.remote_config.self_hosted_endpoint = tas.self_hosted_endpoint.clone();
        config.remote_config.retry_delays = RETRY_DELAYS.to_vec();
        config.remote_config.fetch_timeout = FETCH_TIMEOUT;
        config.remote_config.refresh_interval = REFRESH_INTERVAL;
        Self { tas, config, edges: memory_edges() }
    }

    /// The fetch with the world's configuration as it is now.
    pub fn fetch(&self) -> RemoteConfig {
        RemoteConfig::new(Arc::new(self.config.clone()), &self.edges).unwrap()
    }
}
