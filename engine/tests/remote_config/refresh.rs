//! The refresh: a fetch at once and then every refresh interval until the task is dropped (shortened
//! timers, real time); the stored configuration loaded into the flags; and the engine's first start
//! fetching.

use std::sync::Arc;
use std::time::Duration;

use phonelink_engine::api::engine::Engine;
use phonelink_engine::edge::SecureStore;
use phonelink_engine::edge::testing::MemoryStore;
use phonelink_engine::flags::{Flags, IntFlag};
use phonelink_engine::remote_config::{RESPONSE_KEY, RemoteConfigError, load_stored};
use serde_json::json;

use crate::assert_matches;
use crate::support::common::eventually;
use crate::support::engine_world;
use crate::support::remote_config_world::{FakeTas, REFRESH_INTERVAL, Reply, World, config_body};

const TURN: IntFlag = IntFlag::on_read("AAOWC63", 0);

#[tokio::test]
async fn the_refresh_fetches_at_once_and_every_refresh_interval_until_it_is_dropped() {
    let w = World::new().await;
    w.tas.script((0..8).map(|_| Reply::status(304)));

    let task = w.fetch().spawn_refresh();
    assert!(eventually(|| w.tas.count() == 1).await, "a fetch at once");
    tokio::time::sleep(REFRESH_INTERVAL / 4).await;
    assert_eq!(w.tas.count(), 1, "none before the interval");
    assert!(eventually(|| w.tas.count() == 2).await, "one after the interval");

    drop(task);
    let at_drop = w.tas.count();
    tokio::time::sleep(REFRESH_INTERVAL * 3).await;
    assert_eq!(w.tas.count(), at_drop, "none after the task is dropped");
}

#[tokio::test]
async fn the_stored_configuration_is_what_the_flags_of_a_new_process_read() {
    let w = World::new().await;
    w.tas.script([Reply::ok(&config_body(json!({ "AAOWC63": 3600 })))]);
    w.fetch().fetch().await.unwrap();

    let next_process = Flags::default();
    assert_eq!(next_process.int(&TURN), 0, "before the load: the compiled default");
    load_stored(w.edges.store.as_ref(), &next_process).unwrap();
    assert_eq!(next_process.int(&TURN), 3600);
}

#[test]
fn a_corrupt_stored_configuration_fails_the_load() {
    let store = MemoryStore::new();
    store.store(RESPONSE_KEY.into(), b"{".to_vec()).unwrap();
    assert_matches!(load_stored(&store, &Flags::default()), Err(RemoteConfigError::Corrupt { .. }));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_engines_first_start_fetches_into_the_flags_every_core_reads() {
    let tas = FakeTas::start().await;
    tas.script([Reply::ok(&config_body(json!({ "AAOWC63": 3600 })))]);
    let w = engine_world::World::new(None).await;
    let mut config = w.config();
    config.remote_config.endpoint = tas.endpoint.clone();
    let edges = w.h.edges();
    let flags = edges.flags.clone();

    let engine = Engine::with_config(config, edges, engine_world::World::feature_edges(), w.h.events.clone());
    engine.start().await.expect("start");
    assert!(eventually(|| flags.int(&TURN) == 3600).await, "fetched at the first start");

    engine.stop().await.unwrap();
    engine.start().await.expect("start again");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(tas.count(), 1, "a later start does not fetch again");
    assert!(Arc::ptr_eq(&engine.current_core().unwrap().edges.flags.served().unwrap(), &flags.served().unwrap()));
}
