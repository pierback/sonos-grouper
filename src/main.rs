use sonos_grouper::{GrouperSettings, run_forever};

#[tokio::main]
async fn main() {
    run_forever(GrouperSettings::default()).await;
}
