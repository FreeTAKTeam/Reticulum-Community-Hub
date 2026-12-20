use super::{
    MissionRecord, RchCore, RchCoreError, TeamMemberRecord, Value, normalize_required_identity,
    required_text, string_list, utc_now_ms,
};

impl RchCore {
    pub(super) fn replace_mission_zones_from_args(
        &mut self,
        args: &Value,
    ) -> Result<MissionRecord, RchCoreError> {
        let mission_uid = required_text(args, &["mission_uid"])?;
        if !self.missions.contains_key(&mission_uid) {
            return Err(RchCoreError::MissionNotFound);
        }
        let raw_zone_ids = args
            .get("zone_ids")
            .ok_or_else(|| RchCoreError::InvalidPayload("zone_ids is required".to_string()))?;
        let zone_ids = string_list(Some(raw_zone_ids), "zone_ids")?;
        let mut desired = std::collections::BTreeSet::new();
        for zone_id in zone_ids {
            if !self.zones.contains_key(&zone_id) {
                return Err(RchCoreError::InvalidPayload(format!(
                    "Zone '{zone_id}' not found"
                )));
            }
            desired.insert(zone_id);
        }
        self.mission_zone_links
            .retain(|(linked_mission_uid, _)| linked_mission_uid != &mission_uid);
        for zone_id in desired {
            self.mission_zone_links
                .insert((mission_uid.clone(), zone_id));
        }
        let mission = self
            .missions
            .get_mut(&mission_uid)
            .ok_or(RchCoreError::MissionNotFound)?;
        mission.updated_ts_ms = utc_now_ms();
        Ok(mission.clone())
    }

    pub(super) fn replace_team_member_clients_from_args(
        &mut self,
        args: &Value,
    ) -> Result<TeamMemberRecord, RchCoreError> {
        let uid = required_text(args, &["team_member_uid", "uid"])?;
        if !self.team_members.contains_key(&uid) {
            return Err(RchCoreError::TeamMemberNotFound);
        }
        let raw_identities = args.get("client_identities").ok_or_else(|| {
            RchCoreError::InvalidPayload("client_identities is required".to_string())
        })?;
        let identities = string_list(Some(raw_identities), "client_identities")?;
        let mut desired = std::collections::BTreeSet::new();
        for raw_identity in identities {
            let normalized =
                normalize_required_identity(Some(raw_identity.as_str()), "client_identities")?;
            desired.insert(normalized);
        }
        self.team_member_client_links
            .retain(|(member_uid, _)| member_uid != &uid);
        for identity in desired {
            self.team_member_client_links
                .insert((uid.clone(), identity));
        }
        self.refresh_team_member_clients(&uid)
    }
}
