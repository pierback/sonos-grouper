use crate::{
    error::{GrouperError, Result},
    topology::{ActiveGroup, GroupPlan, JoinAction, TopologyRoom, speaker_key},
};
use futures_util::TryStreamExt;
use sonor::{Speaker, SpeakerInfo};
use std::{
    collections::{HashMap, hash_map::Entry},
    time::Duration,
};

const SONOS_VOLUME_MAX: u16 = 100;

pub(crate) struct SonosNetwork {
    rooms_by_key: HashMap<String, Room>,
    topology_rooms: Vec<TopologyRoom>,
    active_groups: Vec<ActiveGroup>,
}

impl SonosNetwork {
    pub(crate) async fn discover(timeout: Duration) -> Result<Self> {
        let rooms_by_key = discover_rooms(timeout).await?;
        if rooms_by_key.is_empty() {
            Ok(Self {
                rooms_by_key,
                topology_rooms: Vec::new(),
                active_groups: Vec::new(),
            })
        } else {
            let Some(seed_room) = rooms_by_key.values().next() else {
                unreachable!("non-empty Sonos room map must contain a room")
            };

            let sonos_topology = SonosTopology::load(&seed_room.speaker).await?;
            let topology_rooms = topology_rooms(&rooms_by_key, &sonos_topology.room_uuids)?;

            Ok(Self {
                rooms_by_key,
                topology_rooms,
                active_groups: sonos_topology.active_groups,
            })
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.rooms_by_key.is_empty()
    }

    pub(crate) fn topology_rooms(&self) -> &[TopologyRoom] {
        &self.topology_rooms
    }

    pub(crate) fn active_groups(&self) -> &[ActiveGroup] {
        &self.active_groups
    }

    pub(crate) async fn execute_grouping_plan(&self, plan: &GroupPlan) -> Result<()> {
        let mut coordinator_volumes_by_key = HashMap::new();

        for action in plan.actions() {
            let coordinator_volume = self
                .coordinator_volume(action, &mut coordinator_volumes_by_key)
                .await?;
            self.execute_join(action, coordinator_volume).await?;
        }

        Ok(())
    }

    async fn coordinator_volume(
        &self,
        action: &JoinAction,
        coordinator_volumes_by_key: &mut HashMap<String, u16>,
    ) -> Result<u16> {
        if let Some(volume) = coordinator_volumes_by_key
            .get(action.coordinator_key())
            .copied()
        {
            Ok(volume)
        } else {
            let coordinator =
                self.room_by_key(action.coordinator_key(), action.coordinator_name())?;
            let volume = coordinator.speaker.volume().await?;
            validate_volume(&coordinator.name, volume)?;
            coordinator_volumes_by_key.insert(action.coordinator_key().to_string(), volume);

            Ok(volume)
        }
    }

    async fn execute_join(&self, action: &JoinAction, coordinator_volume: u16) -> Result<()> {
        let room = self.room_by_key(action.room_key(), action.room_name())?;
        join_room_to_coordinator(room, action.coordinator_uuid()).await?;
        align_speaker_volume(room, coordinator_volume).await?;
        println!("Joined {} to {}", room.name, action.coordinator_name());

        Ok(())
    }

    fn room_by_key(&self, room_key: &str, room_name: &str) -> Result<&Room> {
        self.rooms_by_key
            .get(room_key)
            .ok_or_else(|| GrouperError::RoomMissingFromDiscovery {
                room_name: room_name.to_string(),
            })
    }
}

#[derive(Debug)]
struct Room {
    name: String,
    speaker: Speaker,
}

struct SonosTopology {
    active_groups: Vec<ActiveGroup>,
    room_uuids: HashMap<String, String>,
}

impl SonosTopology {
    async fn load(speaker: &Speaker) -> Result<Self> {
        let groups = speaker.zone_group_state().await?;
        let group_count = groups.len();
        let room_count = groups.values().map(Vec::len).sum();
        let mut topology = Self {
            active_groups: Vec::with_capacity(group_count),
            room_uuids: HashMap::with_capacity(room_count),
        };

        for (coordinator_uuid, members) in groups {
            topology.add_group(&coordinator_uuid, members)?;
        }

        topology
            .active_groups
            .sort_by(|left, right| left.coordinator().key().cmp(right.coordinator().key()));

        Ok(topology)
    }

    fn add_group(&mut self, coordinator_uuid: &str, members: Vec<SpeakerInfo>) -> Result<()> {
        let mut coordinator = None;
        let mut member_names = Vec::with_capacity(members.len());

        for member in members {
            let member_name = member.name().to_string();
            let member_uuid = member.uuid().to_string();
            match self.room_uuids.entry(speaker_key(&member_name)) {
                Entry::Occupied(_) => {
                    Err(GrouperError::DuplicateRoomName {
                        room_name: member_name.clone(),
                    })?;
                }
                Entry::Vacant(room_uuid) => {
                    room_uuid.insert(member_uuid.clone());
                }
            }

            if member_uuid.eq_ignore_ascii_case(coordinator_uuid) {
                coordinator = Some(TopologyRoom::new(member_name.clone(), member_uuid));
            }

            member_names.push(member_name);
        }

        if member_names.len() <= 1 {
            Ok(())
        } else {
            let Some(coordinator) = coordinator else {
                Err(GrouperError::MissingCoordinator {
                    coordinator_uuid: coordinator_uuid.to_string(),
                })?
            };

            self.active_groups
                .push(ActiveGroup::new(coordinator, member_names));

            Ok(())
        }
    }
}

async fn discover_rooms(timeout: Duration) -> Result<HashMap<String, Room>> {
    let mut devices = sonor::discover(timeout).await?;
    let mut rooms_by_key = HashMap::new();

    while let Some(speaker) = devices.try_next().await? {
        let name = speaker.name().await?;
        match rooms_by_key.entry(speaker_key(&name)) {
            Entry::Occupied(_) => {
                Err(GrouperError::DuplicateRoomName { room_name: name })?;
            }
            Entry::Vacant(room) => {
                room.insert(Room { name, speaker });
            }
        }
    }

    Ok(rooms_by_key)
}

fn topology_rooms(
    rooms_by_key: &HashMap<String, Room>,
    room_uuids: &HashMap<String, String>,
) -> Result<Vec<TopologyRoom>> {
    rooms_by_key
        .iter()
        .map(|(room_key, room)| {
            let uuid =
                room_uuids
                    .get(room_key)
                    .ok_or_else(|| GrouperError::RoomMissingFromTopology {
                        room_name: room.name.clone(),
                    })?;

            Ok(TopologyRoom::new(room.name.clone(), uuid.clone()))
        })
        .collect()
}

async fn align_speaker_volume(room: &Room, coordinator_volume: u16) -> Result<()> {
    let room_volume = room.speaker.volume().await?;
    validate_volume(&room.name, room_volume)?;

    if coordinator_volume != room_volume {
        room.speaker.set_volume(coordinator_volume).await?;
    }

    Ok(())
}

async fn join_room_to_coordinator(room: &Room, coordinator_uuid: &str) -> Result<()> {
    validate_coordinator_uuid(&room.name, coordinator_uuid)?;

    let transport_uri = coordinator_transport_uri(coordinator_uuid);
    room.speaker.set_transport_uri(&transport_uri, "").await?;

    Ok(())
}

fn coordinator_transport_uri(coordinator_uuid: &str) -> String {
    format!("x-rincon:{coordinator_uuid}")
}

fn validate_coordinator_uuid(room_name: &str, coordinator_uuid: &str) -> Result<()> {
    if coordinator_uuid.is_empty() || coordinator_uuid.chars().any(is_xml_control_character) {
        Err(GrouperError::InvalidCoordinatorUuid {
            room_name: room_name.to_string(),
            coordinator_uuid: coordinator_uuid.to_string(),
        })
    } else {
        Ok(())
    }
}

fn is_xml_control_character(character: char) -> bool {
    matches!(character, '<' | '>' | '&' | '\'' | '"')
}

fn validate_volume(room_name: &str, volume: u16) -> Result<()> {
    if volume > SONOS_VOLUME_MAX {
        Err(GrouperError::InvalidVolume {
            room_name: room_name.to_string(),
            volume,
        })
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coordinator_transport_uri_targets_coordinator_uuid() {
        let transport_uri = coordinator_transport_uri("RINCON_00000000000001400");

        assert_eq!(transport_uri, "x-rincon:RINCON_00000000000001400");
    }

    #[test]
    fn coordinator_uuid_rejects_xml_control_characters() {
        let error = validate_coordinator_uuid("Kitchen", "RINCON_<bad>").unwrap_err();

        assert!(matches!(
            error,
            GrouperError::InvalidCoordinatorUuid { room_name, .. } if room_name == "Kitchen"
        ));
    }

    #[test]
    fn coordinator_uuid_rejects_empty_values() {
        let error = validate_coordinator_uuid("Kitchen", "").unwrap_err();

        assert!(matches!(
            error,
            GrouperError::InvalidCoordinatorUuid { room_name, .. } if room_name == "Kitchen"
        ));
    }
}
