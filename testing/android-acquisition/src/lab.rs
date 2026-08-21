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
    let mut input = String::new();
    let _ = std::io::stdin().read_line(&mut input);
}
