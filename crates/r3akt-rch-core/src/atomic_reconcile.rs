use super::{
    MissionCommandEnvelope, MissionRecord, RchCore, RchCoreError, TeamMemberRecord, Uuid, Value,
    json, normalize_mission_role, normalize_required_identity, normalize_subject_id,
    normalize_subject_type, operation_rights::operation_right_key, optional_text, required_text,
    string_list, utc_now_ms,
};

enum ValidatedMissionAccessChange {
    Assign {
        mission_uid: String,
        subject_type: String,
        subject_id: String,
        role: String,
    },
    Revoke {
        mission_uid: String,
        subject_type: String,
        subject_id: String,
    },
}

struct ValidatedGrantChange {
    subject_type: String,
    subject_id: String,
    operation: String,
    scope_type: String,
    scope_id: String,
    granted: bool,
}

impl RchCore {
    pub(super) fn link_mission_zone(
        &mut self,
        mission_uid: &str,
        zone_id: &str,
    ) -> Result<MissionRecord, RchCoreError> {
        let mission = self
            .missions
            .get_mut(mission_uid)
            .ok_or(RchCoreError::MissionNotFound)?;
        if !self.zones.contains_key(zone_id) {
            return Err(RchCoreError::InvalidPayload(format!(
                "Zone '{zone_id}' not found"
            )));
        }
        self.mission_zone_links
            .insert((mission_uid.to_string(), zone_id.to_string()));
        mission.updated_ts_ms = utc_now_ms();
        Ok(mission.clone())
    }

    pub(super) fn unlink_mission_zone(
        &mut self,
        mission_uid: &str,
        zone_id: &str,
    ) -> Result<MissionRecord, RchCoreError> {
        let mission = self
            .missions
            .get_mut(mission_uid)
            .ok_or(RchCoreError::MissionNotFound)?;
        self.mission_zone_links
            .remove(&(mission_uid.to_string(), zone_id.to_string()));
        mission.updated_ts_ms = utc_now_ms();
        Ok(mission.clone())
    }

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

    pub(super) fn apply_rights_batch(&mut self, args: &Value) -> Result<Value, RchCoreError> {
        let raw_access = args
            .get("mission_access_changes")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        let raw_grants = args
            .get("grant_changes")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);

        // Validate every mutation before applying any state change (all-or-nothing).
        let mut validated_access = Vec::with_capacity(raw_access.len());
        for entry in raw_access {
            let action = required_text(entry, &["action"])?;
            let mission_uid = required_text(entry, &["mission_uid"])?;
            let subject_type = normalize_subject_type(&required_text(entry, &["subject_type"])?)?;
            let subject_id =
                normalize_subject_id(&subject_type, &required_text(entry, &["subject_id"])?)?;
            match action.as_str() {
                "assign" => {
                    if !self.missions.contains_key(&mission_uid) {
                        return Err(RchCoreError::MissionNotFound);
                    }
                    if subject_type == "team_member" && !self.team_members.contains_key(&subject_id)
                    {
                        return Err(RchCoreError::TeamMemberNotFound);
                    }
                    let raw_role = optional_text(entry, &["role"])
                        .or_else(|| {
                            self.missions
                                .get(&mission_uid)
                                .and_then(|mission| mission.default_role.clone())
                        })
                        .unwrap_or_else(|| "MISSION_SUBSCRIBER".to_string());
                    let role = normalize_mission_role(&raw_role, "role")?;
                    validated_access.push(ValidatedMissionAccessChange::Assign {
                        mission_uid,
                        subject_type,
                        subject_id,
                        role,
                    });
                }
                "revoke" => {
                    validated_access.push(ValidatedMissionAccessChange::Revoke {
                        mission_uid,
                        subject_type,
                        subject_id,
                    });
                }
                other => {
                    return Err(RchCoreError::InvalidPayload(format!(
                        "Unsupported mission access action '{other}'"
                    )));
                }
            }
        }

        let mut validated_grants = Vec::with_capacity(raw_grants.len());
        for entry in raw_grants {
            let action = required_text(entry, &["action"])?;
            let granted = match action.as_str() {
                "grant" => true,
                "revoke" => false,
                other => {
                    return Err(RchCoreError::InvalidPayload(format!(
                        "Unsupported operation right action '{other}'"
                    )));
                }
            };
            let subject_type = required_text(entry, &["subject_type"])?;
            let subject_id = required_text(entry, &["subject_id"])?;
            let operation = required_text(entry, &["operation"])?;
            let scope_type =
                optional_text(entry, &["scope_type"]).unwrap_or_else(|| "global".to_string());
            let scope_id = optional_text(entry, &["scope_id"]).unwrap_or_default();
            let (subject_type, subject_id, operation, scope_type, scope_id) = operation_right_key(
                &subject_type,
                &subject_id,
                &operation,
                &scope_type,
                &scope_id,
            )?;
            validated_grants.push(ValidatedGrantChange {
                subject_type,
                subject_id,
                operation,
                scope_type,
                scope_id,
                granted,
            });
        }

        let mut applied_access = Vec::with_capacity(validated_access.len());
        for change in validated_access {
            match change {
                ValidatedMissionAccessChange::Assign {
                    mission_uid,
                    subject_type,
                    subject_id,
                    role,
                } => {
                    self.assign_mission_access_role(
                        &mission_uid,
                        &subject_type,
                        &subject_id,
                        &role,
                    )?;
                    if let Some(assignment) = self.mission_access_assignments.get(&(
                        mission_uid,
                        subject_type,
                        subject_id,
                    )) {
                        applied_access.push(Self::mission_access_assignment_value(assignment));
                    }
                }
                ValidatedMissionAccessChange::Revoke {
                    mission_uid,
                    subject_type,
                    subject_id,
                } => {
                    let deleted = self
                        .mission_access_assignments
                        .remove(&(
                            mission_uid.clone(),
                            subject_type.clone(),
                            subject_id.clone(),
                        ))
                        .is_some();
                    applied_access.push(json!({
                        "mission_uid": mission_uid,
                        "subject_type": subject_type,
                        "subject_id": subject_id,
                        "deleted": deleted,
                    }));
                }
            }
        }

        let mut applied_grants = Vec::with_capacity(validated_grants.len());
        for change in validated_grants {
            let record = if change.granted {
                self.grant_operation_right(
                    &change.subject_type,
                    &change.subject_id,
                    &change.operation,
                    &change.scope_type,
                    &change.scope_id,
                )?
            } else {
                self.revoke_operation_right(
                    &change.subject_type,
                    &change.subject_id,
                    &change.operation,
                    &change.scope_type,
                    &change.scope_id,
                )?
            };
            applied_grants.push(json!({
                "grant_uid": record.grant_uid,
                "subject_type": record.subject_type,
                "subject_id": record.subject_id,
                "operation": record.operation,
                "scope_type": record.scope_type,
                "scope_id": if record.scope_id.is_empty() { Value::Null } else { json!(record.scope_id) },
                "granted": record.granted,
            }));
        }

        Ok(json!({
            "applied_mission_access": applied_access,
            "applied_grants": applied_grants,
        }))
    }

    pub(super) fn assign_task_with_asset(
        &mut self,
        command: &MissionCommandEnvelope,
    ) -> Result<Value, RchCoreError> {
        let mission_uid = required_text(&command.args, &["mission_uid"])?;
        if !self.missions.contains_key(&mission_uid) {
            return Err(RchCoreError::MissionNotFound);
        }
        let task_uid = required_text(&command.args, &["task_uid"])?;
        if !self.checklist_tasks.contains_key(&task_uid) {
            return Err(RchCoreError::InvalidPayload(format!(
                "Checklist task '{task_uid}' not found"
            )));
        }
        let team_member_rns_identity = required_text(&command.args, &["team_member_rns_identity"])?;
        self.ensure_team_member_identity_exists(&team_member_rns_identity)?;
        let status =
            optional_text(&command.args, &["status"]).unwrap_or_else(|| "PENDING".to_string());
        let existing_asset_uid = optional_text(&command.args, &["asset_uid"]);

        let (created_asset, resolved_asset_uid) = if let Some(asset_uid) = existing_asset_uid {
            (None, asset_uid)
        } else {
            let asset_name =
                optional_text(&command.args, &["default_asset_name"]).unwrap_or_else(|| {
                    let short = Uuid::new_v4().simple().to_string();
                    format!("ASSET-{}", short[..6].to_uppercase())
                });
            let mut asset_args = json!({
                "name": asset_name,
                "asset_type": "FIELD_UNIT",
                "status": "AVAILABLE",
            });
            if let Some(team_member_uid) = optional_text(&command.args, &["team_member_uid"]) {
                asset_args["team_member_uid"] = json!(team_member_uid);
            }
            let asset = self.upsert_asset_from_args(&asset_args)?;
            let mission_uids = self.mission_uids_for_asset_upsert(&asset, None);
            self.emit_auto_asset_mission_changes(
                command,
                mission_uids,
                "mission.asset.upserted",
                "ADD_CONTENT",
                &asset,
            );
            let uid = asset.asset_uid.clone();
            (Some(Self::asset_value(&asset)), uid)
        };

        let mut assignment_args = json!({
            "mission_uid": mission_uid,
            "task_uid": task_uid,
            "team_member_rns_identity": team_member_rns_identity,
            "assets": [resolved_asset_uid],
            "status": status,
        });
        if let Some(assignment_uid) = optional_text(&command.args, &["assignment_uid"]) {
            assignment_args["assignment_uid"] = json!(assignment_uid);
        }
        if let Some(notes) = optional_text(&command.args, &["notes"]) {
            assignment_args["notes"] = json!(notes);
        }
        let assignment = self.upsert_assignment_from_args(&assignment_args)?;
        self.emit_auto_assignment_mission_change(
            command,
            &assignment,
            "mission.assignment.upserted",
            "assignment_upsert",
            "ADD_CONTENT",
            None,
        )?;

        Ok(json!({
            "asset": created_asset,
            "assignment": self.assignment_value(&assignment),
        }))
    }
}
