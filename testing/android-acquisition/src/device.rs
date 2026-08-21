use std::collections::BTreeSet;
use std::time::Duration;

use nmp::{Demand, Engine, EngineConfig, EngineError, Filter, Freshness, LiveQuery, ReadRouting};
use nostr::RelayUrl;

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
        store_path: Some("/data/local/tmp/nmp-acquisition-156.redb".to_string()),
        max_relays: 1,
        ..EngineConfig::default()
    }) {
        Ok(engine) => engine,
        Err(error) => connect_fail(error),
    };
    println!("STAGE=CONNECT");

    let subscription = match engine.observe(query, None) {
        Ok(subscription) => subscription,
        Err(_) => fail("POLLER"),
    };
    println!("STAGE=POLLER");
    println!("STAGE=WRITE");
    if subscription.recv_timeout(Duration::from_secs(20)).is_err() {
        fail("FRAME");
    }
    println!("STAGE=FRAME");
    println!("RESULT=PASS");
    engine.shutdown();
}
