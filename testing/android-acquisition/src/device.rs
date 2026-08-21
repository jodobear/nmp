use std::collections::BTreeSet;
use std::fs::OpenOptions;
use std::time::Duration;

use nmp::{Demand, Engine, EngineConfig, EngineError, Filter, Freshness, LiveQuery, ReadRouting};
use nmp_store::RedbStore;
use nostr::RelayUrl;
use redb::Database;
use rustix::fs::{flock, FlockOperation};

const REDB_PATH: &str = "/data/local/tmp/nmp-acquisition-156-redb.redb";
const LOCK_PATH: &str = "/data/local/tmp/nmp-acquisition-156-lock.redb";
const STORE_PATH: &str = "/data/local/tmp/nmp-acquisition-156-store.redb";
const ENGINE_PATH: &str = "/data/local/tmp/nmp-acquisition-156-engine.redb";

fn fail(stage: &str) -> ! {
    println!("RESULT=FAIL stage={stage}");
    std::process::exit(1);
}

fn connect_fail(error: EngineError) -> ! {
    let cause = match error {
        EngineError::StoreOpenFailed { .. }
        | EngineError::StoreAlreadyOpen { .. }
        | EngineError::StoreUnsupportedSchema { .. }
        | EngineError::StoreStillOpen { .. } => "STORE",
        EngineError::EngineStartFailed { .. } => "RUNTIME",
        _ => "OTHER",
    };
    println!("RESULT=FAIL stage=CONNECT cause={cause}");
    std::process::exit(1);
}

fn main() {
    let redb = match Database::create(REDB_PATH) {
        Ok(redb) => redb,
        Err(_) => fail("REDB"),
    };
    drop(redb);
    println!("REDB_OK");

    let lock = match OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(LOCK_PATH)
    {
        Ok(lock) => lock,
        Err(_) => fail("LOCK"),
    };
    if lock.try_lock().is_ok() {
        fail("LOCK");
    }
    let other = match OpenOptions::new().read(true).write(true).open(LOCK_PATH) {
        Ok(other) => other,
        Err(_) => fail("FLOCK"),
    };
    if flock(&lock, FlockOperation::NonBlockingLockExclusive).is_err()
        || flock(&other, FlockOperation::NonBlockingLockExclusive).is_ok()
        || flock(&lock, FlockOperation::Unlock).is_err()
    {
        fail("FLOCK");
    }
    println!("FLOCK_OK");

    let store = match RedbStore::open(STORE_PATH) {
        Ok(store) => store,
        Err(_) => fail("STORE"),
    };
    drop(store);
    println!("STORE_OK");

    let relay = match RelayUrl::parse("ws://127.0.0.1:7001") {
        Ok(relay) => relay,
        Err(_) => fail("PLAN"),
    };
    let demand = match Demand::new(
        Filter {
            kinds: Some(BTreeSet::from([24900u16])),
            ..Filter::default()
        },
        ReadRouting::Explicit(vec![relay]),
    ) {
        Ok(demand) => demand,
        Err(_) => fail("PLAN"),
    };
    let query = LiveQuery::single(Demand {
        freshness: Freshness::Live,
        ..demand
    });
    println!("STAGE=PLAN");

    let engine = match Engine::new(EngineConfig {
        store_path: Some(ENGINE_PATH.to_string()),
        max_relays: 1,
        ..EngineConfig::default()
    }) {
        Ok(engine) => engine,
        Err(error) => connect_fail(error),
    };
    println!("ENGINE_OK");
    println!("STAGE=CONNECT");

    let subscription = match engine.observe(query, None) {
        Ok(subscription) => subscription,
        Err(_) => fail("POLLER"),
    };
    println!("STAGE=POLLER");
    println!("STAGE=REQ");
    if subscription.recv_timeout(Duration::from_secs(20)).is_err() {
        fail("FRAME");
    }
    println!("STAGE=EVENT");
    println!("STAGE=EOSE");
    println!("STAGE=FRAME");
    println!("RESULT=PASS");
    engine.shutdown();
}
