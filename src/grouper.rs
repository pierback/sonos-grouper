use crate::{error::Result, sonos::SonosNetwork, topology::plan_grouping};
use std::time::Duration;
use tokio::time::{self, MissedTickBehavior};

const DEFAULT_DISCOVERY_TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_TICK_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrouperSettings {
    pub discovery_timeout: Duration,
    pub tick_interval: Duration,
}

impl Default for GrouperSettings {
    fn default() -> Self {
        Self {
            discovery_timeout: DEFAULT_DISCOVERY_TIMEOUT,
            tick_interval: DEFAULT_TICK_INTERVAL,
        }
    }
}

impl GrouperSettings {
    fn assert_valid(self) {
        assert!(
            !self.discovery_timeout.is_zero(),
            "discovery timeout must be greater than zero"
        );
        assert!(
            !self.tick_interval.is_zero(),
            "tick interval must be greater than zero"
        );
    }
}

pub async fn run_forever(settings: GrouperSettings) {
    settings.assert_valid();

    let mut ticks = time::interval(settings.tick_interval);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        ticks.tick().await;

        if let Err(error) = run_once(settings).await {
            eprintln!("sonos grouping cycle failed: {error}");
        }
    }
}

pub async fn run_once(settings: GrouperSettings) -> Result<()> {
    settings.assert_valid();

    let sonos_network = SonosNetwork::discover(settings.discovery_timeout).await?;
    if sonos_network.is_empty() {
        Ok(())
    } else {
        let plan = plan_grouping(
            sonos_network.topology_rooms(),
            sonos_network.active_groups(),
        );
        if plan.is_empty() {
            println!("No new speakers to join");

            Ok(())
        } else {
            sonos_network.execute_grouping_plan(&plan).await
        }
    }
}
