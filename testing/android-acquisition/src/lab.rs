use nmp_relay_lab::{RelayLab, Script};
use nostr::{EventBuilder, Keys, Kind, Timestamp};

#[tokio::main]
async fn main() {
    let keys = Keys::generate();
    let event = EventBuilder::new(Kind::from(24900u16), "")
        .custom_created_at(Timestamp::now())
        .sign_with_keys(&keys)
        .expect("fixture event signs");
    let _relay = RelayLab::start_on_port(7001, Script::new().seed(vec![event])).await;
    println!("RELAY_READY");
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let record = _relay.record();
        if !record.reqs().is_empty() && !record.eosed_subscription_ids().is_empty() {
            println!("RELAY_SERVED");
            break;
        }
        if tokio::time::Instant::now() >= deadline {
            std::process::exit(1);
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    std::future::pending::<()>().await;
}
