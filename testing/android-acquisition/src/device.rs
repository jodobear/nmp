use std::collections::BTreeSet;
use std::env;
use std::fs::OpenOptions;
use std::time::{Duration, Instant};

use nmp::{
    Demand, Engine, EngineConfig, EngineError, Filter, Freshness, LiveQuery, ReadRouting,
    SourceStatus,
};
use nmp_store::{RedbStore, RedbStoreOpenError, RedbStoreResetError};
use nostr::RelayUrl;
use redb::Database;
use rustix::fs::{flock, FlockOperation};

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
    let Ok([redb_path, lock_path, store_path, engine_path]): Result<[String; 4], _> =
        env::args().skip(1).collect::<Vec<_>>().try_into()
    else {
        fail("ARGS");
    };

    let redb = match Database::create(&redb_path) {
        Ok(redb) => redb,
        Err(_) => fail("REDB"),
    };
    drop(redb);
    println!("REDB_OK");

    let lock = match OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(&lock_path)
    {
        Ok(lock) => lock,
        Err(_) => fail("LOCK"),
    };
    if lock.try_lock().is_ok() {
        fail("LOCK");
    }
    let other = match OpenOptions::new().read(true).write(true).open(&lock_path) {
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

    let store = match RedbStore::open(&store_path) {
        Ok(store) => store,
        Err(_) => fail("STORE"),
    };
    if !matches!(
        RedbStore::open(&store_path),
        Err(RedbStoreOpenError::StoreAlreadyOpen { .. })
    ) {
        fail("STORE_SECOND_OPEN");
    }
    if !matches!(
        RedbStore::reset(&store_path),
        Err(RedbStoreResetError::StoreStillOpen { .. })
    ) {
        fail("STORE_LIVE_RESET");
    }
    drop(store);
    let reopened = match RedbStore::open(&store_path) {
        Ok(store) => store,
        Err(_) => fail("STORE_REOPEN"),
    };
    drop(reopened);
    if RedbStore::reset(&store_path).is_err() {
        fail("STORE_RESET");
    }
    println!("STORE_LIFETIME_OK");

    let relay = match RelayUrl::parse("ws://127.0.0.1:7001") {
        Ok(relay) => relay,
        Err(_) => fail("PLAN"),
    };
    let demand = match Demand::new(
        Filter {
            kinds: Some(BTreeSet::from([24900u16])),
            ..Filter::default()
        },
        ReadRouting::Explicit(vec![relay.clone()]),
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
        store_path: Some(engine_path),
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

    let deadline = Instant::now() + Duration::from_secs(20);
    let mut row_id = None;
    let mut finished = false;
    while row_id.is_none() || !finished {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            fail("FRAME");
        }
        let frame = match subscription.recv_timeout(left) {
            Ok(frame) => frame,
            Err(_) => fail("FRAME"),
        };
        for delta in &frame.deltas {
            let Some(row) = delta.row() else {
                continue;
            };
            if row.kind().as_u16() != 24900 || !row.sources().contains(&relay) {
                continue;
            }
            if row_id.is_some_and(|seen| seen != delta.id()) {
                fail("EVENT");
            }
            row_id = Some(delta.id());
        }
        finished |= frame.evidence.iter().any(|evidence| {
            evidence.sources.iter().any(|source| {
                source.relay == relay && source.status == SourceStatus::FinishedStoredEvents
            })
        });
    }
    println!("STAGE=EVENT");
    println!("STAGE=EOSE");
    println!("STAGE=FRAME");
    engine.shutdown();
    println!("RESULT=PASS");
}
