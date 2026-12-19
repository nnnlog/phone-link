//! One fetch of the remote configuration over the fake TAS: the request, the outcomes and what they
//! store, the `ETag` rule, the retries and the fetch timeout (shortened timers, real time).

use std::time::Duration;

use phonelink_engine::flags::{BoolFlag, IntFlag};
use phonelink_engine::identification::LOGICAL_DEVICE_ID_KEY;
use phonelink_engine::remote_config::{CLIENT_ID_KEY, FetchOutcome, RESPONSE_KEY, RemoteConfigError};
use serde_json::json;

use crate::assert_matches;
use crate::support::remote_config_world::{CLOSED_ENDPOINT, FETCH_TIMEOUT, RETRY_DELAYS, Reply, World, config_body};

const TURN: IntFlag = IntFlag::on_read("AAOWC63", 0);
const RING: BoolFlag = BoolFlag::on_read("EnableRingMyPhonePL", false);

fn stored(w: &World, key: &str) -> Option<String> {
    w.edges.store.load(key.into()).unwrap().map(|b| String::from_utf8(b).unwrap())
}

#[tokio::test]
async fn the_request_identifies_phone_link_and_this_computer() {
    let w = World::new().await;
    w.tas.script([Reply::ok(&config_body(json!({}))), Reply::ok(&config_body(json!({})))]);

    w.fetch().fetch().await.unwrap();
    w.fetch().fetch().await.unwrap();

    let requests = w.tas.requests();
    let first = &requests[0];
    assert_eq!((first.method.as_str(), first.path.as_str()), ("GET", "tas"));
    let expected = [
        ("cache-control", "no-cache, no-store"),
        ("x-photos-callerid", "9NMPJ99VJBWV"),
        ("x-evoke-ring", ""),
        ("x-winnext-ring", "Public"),
        ("x-winnext-telemetrylevel", "Basic"),
        ("x-winnext-osversion", "10.0.26100.6899"),
        ("x-winnext-appversion", "1.26102.185.0"),
        ("x-winnext-platform", "Desktop"),
        ("x-winnext-cantailor", "True"),
    ];
    for (name, value) in expected {
        assert_eq!(first.header(name), Some(value), "header {name}");
    }

    let client_id = first.header("x-msedge-clientid").unwrap();
    assert!(
        client_id.len() == 38
            && client_id.starts_with('{')
            && client_id.ends_with('}')
            && uuid::Uuid::parse_str(&client_id[1..37]).is_ok()
            && client_id == client_id.to_ascii_lowercase(),
        "client id {client_id}"
    );
    assert_eq!(stored(&w, CLIENT_ID_KEY).as_deref(), Some(client_id), "the client id is stored");
    assert_eq!(requests[1].header("x-msedge-clientid"), Some(client_id), "and kept");

    let device_id = stored(&w, LOGICAL_DEVICE_ID_KEY).unwrap();
    assert_eq!(first.header("x-winnext-pubdeviceid"), Some(device_id.as_str()));
    assert_eq!(first.header("if-none-match"), None, "nothing stored yet");
}

#[tokio::test]
async fn an_accepted_response_replaces_the_stored_configuration_and_the_flags() {
    let w = World::new().await;
    w.tas.script([Reply::ok(&config_body(json!({ "AAOWC63": 3600, "EnableRingMyPhonePL": true })))]);

    assert_eq!(w.fetch().fetch().await.unwrap(), FetchOutcome::Replaced);
    assert_eq!(w.edges.flags.int(&TURN), 3600);
    assert!(w.edges.flags.bool(&RING));
    let response: serde_json::Value = serde_json::from_str(&stored(&w, RESPONSE_KEY).unwrap()).unwrap();
    assert_eq!(response["served"]["configs"][0]["parameters"]["AAOWC63"], json!(3600));

    // A configuration the next response lacks is removed with it.
    w.tas.script([Reply::ok(&json!({ "Configs": [], "Features": ["x"] }))]);
    assert_eq!(w.fetch().fetch().await.unwrap(), FetchOutcome::Replaced);
    assert_eq!(w.edges.flags.int(&TURN), 0);
    assert!(!w.edges.flags.bool(&RING));
}

#[tokio::test]
async fn the_etag_is_sent_only_while_the_stored_request_headers_match() {
    let mut w = World::new().await;
    w.tas.script([
        Reply::ok_with_etag(&config_body(json!({ "AAOWC63": 1 })), "\"e1\""),
        Reply::ok(&config_body(json!({ "AAOWC63": 2 }))),
        Reply::status(304),
    ]);

    w.fetch().fetch().await.unwrap();
    assert_eq!(w.fetch().fetch().await.unwrap(), FetchOutcome::Replaced);
    assert_eq!(w.tas.requests()[1].header("if-none-match"), Some("\"e1\""));

    // The second response carried no ETag: the stored one stays, but the ring header now differs.
    w.config.identity.ring_name = "PreProd".into();
    assert_eq!(w.fetch().fetch().await.unwrap(), FetchOutcome::Kept { status: 304 });
    assert_eq!(w.tas.requests()[2].header("if-none-match"), None, "headers changed: no If-None-Match");
    assert_eq!(w.edges.flags.int(&TURN), 2, "a 304 keeps the configuration");

    w.config.identity.ring_name = "Public".into();
    w.tas.script([Reply::status(304)]);
    w.fetch().fetch().await.unwrap();
    assert_eq!(w.tas.requests()[3].header("if-none-match"), Some("\"e1\""), "the kept ETag, headers equal again");
}

#[tokio::test]
async fn a_null_body_or_a_status_that_is_not_retried_keeps_the_stored_configuration() {
    let cases = [
        (Reply::Respond { status: 200, etag: Some("\"e2\"".into()), body: "null".into() }, FetchOutcome::Null),
        (Reply::status(304), FetchOutcome::Kept { status: 304 }),
        (Reply::status(400), FetchOutcome::Kept { status: 400 }),
        (Reply::status(429), FetchOutcome::Kept { status: 429 }),
        (
            Reply::Respond { status: 403, etag: None, body: config_body(json!({ "AAOWC63": 9 })).to_string() },
            FetchOutcome::Kept { status: 403 },
        ),
    ];

    for (reply, expected) in cases {
        let w = World::new().await;
        w.tas.script([Reply::ok_with_etag(&config_body(json!({ "AAOWC63": 1 })), "\"e1\""), reply]);
        w.fetch().fetch().await.unwrap();
        let before = stored(&w, RESPONSE_KEY);

        assert_eq!(w.fetch().fetch().await.unwrap(), expected);
        assert_eq!(w.tas.count(), 2, "{expected:?}: not retried");
        assert_eq!(w.edges.flags.int(&TURN), 1, "{expected:?}: the configuration stays");
        assert_eq!(stored(&w, RESPONSE_KEY), before, "{expected:?}: the store stays");
    }
}

#[tokio::test]
async fn a_body_that_is_not_a_configuration_ends_the_fetch_with_an_error_and_keeps_the_stored_one() {
    let bodies = [
        "not json".to_string(),
        "[]".to_string(),
        json!({ "AssignmentContext": "" }).to_string(),
        json!({ "Configs": [{ "Id": "YourPhone" }], "AssignmentContext": "" }).to_string(),
        json!({ "Configs": [] }).to_string(),
    ];

    for body in bodies {
        let w = World::new().await;
        w.tas.script([
            Reply::ok(&config_body(json!({ "AAOWC63": 1 }))),
            Reply::Respond { status: 200, etag: None, body: body.clone() },
        ]);
        w.fetch().fetch().await.unwrap();

        assert_matches!(w.fetch().fetch().await, Err(RemoteConfigError::InvalidBody(_)), "body {body}");
        assert_eq!(w.edges.flags.int(&TURN), 1, "body {body}: the configuration stays");
    }
}

#[tokio::test]
async fn server_errors_408_and_404_are_retried_after_each_retry_delay() {
    let w = World::new().await;
    w.tas.script([
        Reply::status(503),
        Reply::status(408),
        Reply::status(404),
        Reply::ok(&config_body(json!({ "AAOWC63": 3600 }))),
    ]);

    let started = std::time::Instant::now();
    assert_eq!(w.fetch().fetch().await.unwrap(), FetchOutcome::Replaced);
    assert!(started.elapsed() >= RETRY_DELAYS.iter().sum::<Duration>(), "waited {:?}", started.elapsed());
    assert_eq!(w.tas.count(), 4);
    assert_eq!(w.edges.flags.int(&TURN), 3600);

    // Three retries at most: the fourth answer is the outcome.
    let w = World::new().await;
    w.tas.script([
        Reply::status(500),
        Reply::status(502),
        Reply::status(599),
        Reply::status(500),
        Reply::ok(&config_body(json!({}))),
    ]);
    assert_eq!(w.fetch().fetch().await.unwrap(), FetchOutcome::Kept { status: 500 });
    assert_eq!(w.tas.count(), 4);
}

#[tokio::test]
async fn a_transport_error_is_retried_and_then_ends_the_fetch() {
    let mut w = World::new().await;
    w.config.remote_config.endpoint = CLOSED_ENDPOINT.into();

    let started = std::time::Instant::now();
    assert_matches!(w.fetch().fetch().await, Err(RemoteConfigError::Transport(_)));
    assert!(
        started.elapsed() >= RETRY_DELAYS.iter().sum::<Duration>(),
        "three retries, each after its delay: {:?}",
        started.elapsed()
    );
    assert_eq!(w.edges.flags.served(), None);
}

#[tokio::test]
async fn the_fetch_is_cancelled_at_the_fetch_timeout_retries_included() {
    let w = World::new().await;
    w.tas.script([Reply::status(500), Reply::status(500), Reply::Hang]);

    let started = std::time::Instant::now();
    assert_matches!(w.fetch().fetch().await, Err(RemoteConfigError::TimedOut));
    let took = started.elapsed();
    assert!(took >= FETCH_TIMEOUT && took < FETCH_TIMEOUT + Duration::from_secs(1), "cancelled after {took:?}");
    assert_eq!(w.tas.count(), 3);
}

#[tokio::test]
async fn the_self_hosted_flag_moves_the_next_fetch_to_the_self_hosted_endpoint() {
    let w = World::new().await;
    w.tas.script([Reply::ok(&config_body(json!({ "SelfHostedTas": true }))), Reply::status(304)]);

    w.fetch().fetch().await.unwrap();
    w.fetch().fetch().await.unwrap();

    let paths: Vec<String> = w.tas.requests().iter().map(|r| r.path.clone()).collect();
    assert_eq!(paths, ["tas", "self-hosted/tas"]);
}
