# sonos-grouper Context

## Domain Vocabulary

- **Room**: A Sonos speaker discovered on the local network, identified by room name and Sonos UUID.
- **Sonos topology**: The zone group state reported by Sonos. It lists every known room, each room UUID, and current group membership.
- **Active group**: A Sonos group with more than one room.
- **Group coordinator**: The room UUID that other rooms join through `x-rincon:<uuid>`.
- **Grouping plan**: The bounded list of join actions required to move discovered standalone rooms into one group.
