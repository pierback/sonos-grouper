use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TopologyRoom {
    name: String,
    key: String,
    uuid: String,
}

impl TopologyRoom {
    pub(crate) fn new(name: String, uuid: String) -> Self {
        assert!(!name.is_empty(), "topology room name must not be empty");
        assert!(!uuid.is_empty(), "topology room uuid must not be empty");

        let key = speaker_key(&name);

        Self { name, key, uuid }
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn key(&self) -> &str {
        &self.key
    }

    pub(crate) fn uuid(&self) -> &str {
        &self.uuid
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActiveGroup {
    coordinator: TopologyRoom,
    member_keys: Vec<String>,
}

impl ActiveGroup {
    pub(crate) fn new(coordinator: TopologyRoom, member_names: Vec<String>) -> Self {
        let member_keys = member_names
            .into_iter()
            .map(|name| speaker_key(&name))
            .collect::<Vec<_>>();
        assert!(
            member_keys.len() > 1,
            "active group must contain at least two rooms"
        );
        assert!(
            member_keys
                .iter()
                .any(|member_key| member_key == coordinator.key()),
            "active group must include its coordinator"
        );

        Self {
            coordinator,
            member_keys,
        }
    }

    pub(crate) fn coordinator(&self) -> &TopologyRoom {
        &self.coordinator
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct JoinAction {
    room_name: String,
    room_key: String,
    coordinator_name: String,
    coordinator_key: String,
    coordinator_uuid: String,
}

impl JoinAction {
    pub(crate) fn room_name(&self) -> &str {
        &self.room_name
    }

    pub(crate) fn room_key(&self) -> &str {
        &self.room_key
    }

    pub(crate) fn coordinator_name(&self) -> &str {
        &self.coordinator_name
    }

    pub(crate) fn coordinator_key(&self) -> &str {
        &self.coordinator_key
    }

    pub(crate) fn coordinator_uuid(&self) -> &str {
        &self.coordinator_uuid
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct GroupPlan {
    actions: Vec<JoinAction>,
}

impl GroupPlan {
    pub(crate) fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }

    pub(crate) fn actions(&self) -> &[JoinAction] {
        &self.actions
    }
}

pub(crate) fn plan_grouping(
    discovered_rooms: &[TopologyRoom],
    active_groups: &[ActiveGroup],
) -> GroupPlan {
    let discovered_room_keys = discovered_room_keys(discovered_rooms);
    let grouped_room_keys = grouped_room_keys(active_groups);
    let mut standalone_rooms = discovered_rooms
        .iter()
        .filter(|room| !grouped_room_keys.contains(room.key()))
        .cloned()
        .collect::<Vec<_>>();
    standalone_rooms.sort_by(|left, right| left.key().cmp(right.key()));

    if let Some(coordinator) = existing_coordinator(active_groups, &discovered_room_keys)
        .or_else(|| standalone_rooms.first().cloned())
    {
        let actions = standalone_rooms
            .into_iter()
            .filter(|room| room.key() != coordinator.key())
            .map(|room| JoinAction {
                coordinator_key: coordinator.key().to_string(),
                room_name: room.name,
                room_key: room.key,
                coordinator_name: coordinator.name().to_string(),
                coordinator_uuid: coordinator.uuid().to_string(),
            })
            .collect();

        GroupPlan { actions }
    } else {
        GroupPlan::default()
    }
}

pub(crate) fn speaker_key(room_name: &str) -> String {
    room_name.to_ascii_lowercase()
}

fn discovered_room_keys(discovered_rooms: &[TopologyRoom]) -> HashSet<String> {
    discovered_rooms
        .iter()
        .map(|room| room.key().to_string())
        .collect()
}

fn grouped_room_keys(active_groups: &[ActiveGroup]) -> HashSet<String> {
    active_groups
        .iter()
        .flat_map(|group| &group.member_keys)
        .cloned()
        .collect()
}

fn existing_coordinator(
    active_groups: &[ActiveGroup],
    discovered_room_keys: &HashSet<String>,
) -> Option<TopologyRoom> {
    active_groups
        .iter()
        .filter(|group| discovered_room_keys.contains(group.coordinator().key()))
        .min_by(|left, right| left.coordinator().key().cmp(right.coordinator().key()))
        .map(|group| group.coordinator().clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_discovery_has_no_work() {
        let plan = plan_grouping(&[], &[]);

        assert!(plan.is_empty());
    }

    #[test]
    fn one_standalone_room_has_no_work() {
        let rooms = topology_rooms(["Kitchen"]);
        let plan = plan_grouping(&rooms, &[]);

        assert!(plan.is_empty());
    }

    #[test]
    fn standalone_rooms_join_the_first_room_by_name() {
        let rooms = topology_rooms(["Office", "Kitchen", "Bedroom"]);
        let plan = plan_grouping(&rooms, &[]);

        assert_eq!(
            plan.actions(),
            &[
                join_action("Kitchen", "Bedroom"),
                join_action("Office", "Bedroom"),
            ]
        );
    }

    #[test]
    fn standalone_rooms_join_an_existing_group() {
        let rooms = topology_rooms(["Kitchen", "Office", "Bedroom"]);
        let groups = vec![active_group("Kitchen", ["Kitchen", "Office"])];
        let plan = plan_grouping(&rooms, &groups);

        assert_eq!(plan.actions(), &[join_action("Bedroom", "Kitchen")]);
    }

    #[test]
    fn grouped_rooms_do_not_rejoin() {
        let rooms = topology_rooms(["Kitchen", "Office"]);
        let groups = vec![active_group("Kitchen", ["Kitchen", "Office"])];
        let plan = plan_grouping(&rooms, &groups);

        assert!(plan.is_empty());
    }

    #[test]
    fn group_membership_is_case_insensitive() {
        let rooms = topology_rooms(["Kitchen", "Office", "Bedroom"]);
        let groups = vec![active_group("Kitchen", ["kitchen", "office"])];
        let plan = plan_grouping(&rooms, &groups);

        assert_eq!(plan.actions(), &[join_action("Bedroom", "Kitchen")]);
    }

    #[test]
    fn unavailable_existing_coordinator_is_not_selected() {
        let rooms = topology_rooms(["Office", "Bedroom"]);
        let groups = vec![active_group("Kitchen", ["Kitchen", "Living Room"])];
        let plan = plan_grouping(&rooms, &groups);

        assert_eq!(plan.actions(), &[join_action("Office", "Bedroom")]);
    }

    #[test]
    fn active_group_action_uses_coordinator_uuid() {
        let rooms = topology_rooms(["Kitchen", "Office", "Bedroom"]);
        let groups = vec![active_group("Kitchen", ["Kitchen", "Office"])];
        let plan = plan_grouping(&rooms, &groups);

        assert_eq!(plan.actions()[0].coordinator_uuid(), uuid("Kitchen"));
    }

    fn room_names<const N: usize>(names: [&str; N]) -> Vec<String> {
        names.into_iter().map(str::to_string).collect()
    }

    fn topology_rooms<const N: usize>(names: [&str; N]) -> Vec<TopologyRoom> {
        names
            .into_iter()
            .map(|name| TopologyRoom::new(name.to_string(), uuid(name)))
            .collect()
    }

    fn active_group<const N: usize>(
        coordinator_name: &str,
        member_names: [&str; N],
    ) -> ActiveGroup {
        ActiveGroup::new(
            TopologyRoom::new(coordinator_name.to_string(), uuid(coordinator_name)),
            room_names(member_names),
        )
    }

    fn join_action(room_name: &str, coordinator_name: &str) -> JoinAction {
        JoinAction {
            room_name: room_name.to_string(),
            room_key: speaker_key(room_name),
            coordinator_name: coordinator_name.to_string(),
            coordinator_key: speaker_key(coordinator_name),
            coordinator_uuid: uuid(coordinator_name),
        }
    }

    fn uuid(name: &str) -> String {
        format!("RINCON_{}", speaker_key(name).replace(' ', "_"))
    }
}
