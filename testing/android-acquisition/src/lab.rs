use std::collections::BTreeSet;
use std::time::Duration;

use nmp_relay_lab::{RelayLab, Script};
use nostr::{EventBuilder, Keys, Kind, Timestamp};

#[tokio::main]
async fn main() {
    let keys = Keys::generate();
    let event = EventBuilder::new(Kind::from(24900u16), "")
        .custom_created_at(Timestamp::now())
        .sign_with_keys(&keys)
        .expect("fixture event signs");
    let event_id = event.id.to_hex();
    let relay = RelayLab::start_on_port(7001, Script::new().seed(vec![event])).await;
    println!("RELAY_READY");
    let served = relay
        .wire()
        .wait_for(Duration::from_secs(30), |record| {
            let reqs = record.reqs();
            let exact = reqs
                .iter()
                .find(|req| req.kinds() == BTreeSet::from([24_900]));
            exact.is_some_and(|req| {
                record.served_event_ids() == [event_id.clone()]
                    && record.eosed_subscription_ids().contains(&req.sub_id)
            })
        })
        .await;
    if !served {
        std::process::exit(1);
    }
    println!("RELAY_SERVED");
    std::future::pending::<()>().await;
}
