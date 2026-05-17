use std::fmt;

pub type Result<T> = std::result::Result<T, GrouperError>;

#[derive(Debug)]
pub enum GrouperError {
    Sonos(sonor::Error),
    DuplicateRoomName {
        room_name: String,
    },
    MissingCoordinator {
        coordinator_uuid: String,
    },
    RoomMissingFromDiscovery {
        room_name: String,
    },
    RoomMissingFromTopology {
        room_name: String,
    },
    InvalidCoordinatorUuid {
        room_name: String,
        coordinator_uuid: String,
    },
    InvalidVolume {
        room_name: String,
        volume: u16,
    },
}

impl fmt::Display for GrouperError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sonos(error) => write!(formatter, "{error}"),
            Self::DuplicateRoomName { room_name } => {
                write!(
                    formatter,
                    "duplicate Sonos room name discovered: {room_name}"
                )
            }
            Self::MissingCoordinator { coordinator_uuid } => write!(
                formatter,
                "zone group coordinator {coordinator_uuid} is missing from its member list"
            ),
            Self::RoomMissingFromDiscovery { room_name } => {
                write!(formatter, "planned room {room_name} was not discovered")
            }
            Self::RoomMissingFromTopology { room_name } => {
                write!(
                    formatter,
                    "discovered room {room_name} was missing from Sonos topology"
                )
            }
            Self::InvalidCoordinatorUuid {
                room_name,
                coordinator_uuid,
            } => write!(
                formatter,
                "room {room_name} cannot join invalid coordinator UUID {coordinator_uuid}"
            ),
            Self::InvalidVolume { room_name, volume } => {
                write!(
                    formatter,
                    "room {room_name} reported invalid volume {volume}"
                )
            }
        }
    }
}

impl std::error::Error for GrouperError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sonos(error) => Some(error),
            _ => None,
        }
    }
}

impl From<sonor::Error> for GrouperError {
    fn from(error: sonor::Error) -> Self {
        Self::Sonos(error)
    }
}
