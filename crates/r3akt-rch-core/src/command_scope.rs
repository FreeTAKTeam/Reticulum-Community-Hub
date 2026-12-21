//! Resolve permission scope from the same persisted target the mutation uses.
use super::{MissionCommandEnvelope, RchCore, optional_text};
impl RchCore {
    pub(super) fn stored_command_missions(
        &self,
        command: &MissionCommandEnvelope,
    ) -> Option<Vec<String>> {
        let kind = command.command_type.as_str();
        if kind == "mission.registry.mission.upsert" {
            return optional_text(&command.args, &["uid", "mission_id"])
                .filter(|uid| self.missions.contains_key(uid))
                .map(|uid| vec![uid]);
        }
        if matches!(
            kind,
            "mission.registry.mission.get"
                | "mission.registry.mission.patch"
                | "mission.registry.mission.delete"
                | "mission.registry.mission.parent.set"
                | "mission.registry.mission.zones.replace"
        ) {
            return optional_text(&command.args, &["mission_uid", "uid"]).map(|uid| vec![uid]);
        }
        if matches!(
            kind,
            "mission.registry.team.get" | "mission.registry.team.delete"
        ) {
            return optional_text(&command.args, &["team_uid", "uid"])
                .filter(|uid| self.teams.contains_key(uid))
                .map(|uid| self.team_mission_ids(&uid));
        }
        if matches!(
            kind,
            "mission.registry.team_member.get"
                | "mission.registry.team_member.delete"
                | "mission.registry.team_member.client.link"
                | "mission.registry.team_member.client.unlink"
                | "mission.registry.team_member.clients.replace"
        ) {
            return optional_text(&command.args, &["team_member_uid", "uid"])
                .filter(|uid| self.team_members.contains_key(uid))
                .map(|uid| self.mission_uids_for_team_member(&uid));
        }
        if kind == "mission.registry.rights.batch.apply" {
            let mut missions = std::collections::BTreeSet::new();
            let mut requires_global = false;
            if let Some(access_changes) = command
                .args
                .get("mission_access_changes")
                .and_then(serde_json::Value::as_array)
            {
                for entry in access_changes {
                    if let Some(mission_uid) = optional_text(entry, &["mission_uid"]) {
                        missions.insert(mission_uid);
                    } else {
                        requires_global = true;
                    }
                }
            }
            if let Some(grant_changes) = command
                .args
                .get("grant_changes")
                .and_then(serde_json::Value::as_array)
            {
                for entry in grant_changes {
                    let scope_type = optional_text(entry, &["scope_type"])
                        .unwrap_or_else(|| "global".to_string())
                        .to_ascii_lowercase();
                    if scope_type == "mission" {
                        if let Some(scope_id) = optional_text(entry, &["scope_id"]) {
                            missions.insert(scope_id);
                        } else {
                            requires_global = true;
                        }
                    } else {
                        requires_global = true;
                    }
                }
            }
            return Some(if !requires_global && missions.len() == 1 {
                missions.into_iter().collect()
            } else {
                Vec::new()
            });
        }
        if kind == "mission.registry.assignment.assign_with_asset" {
            return optional_text(&command.args, &["mission_uid", "mission_id"])
                .map(|uid| vec![uid]);
        }
        None
    }
    pub(super) fn command_scope_error(&self, command: &MissionCommandEnvelope) -> Option<String> {
        let alias = |key| optional_text(&command.args, &[key]);
        if alias("mission_uid")
            .zip(alias("mission_id"))
            .is_some_and(|(a, b)| a != b)
        {
            return Some("conflicting mission aliases".into());
        }
        if command
            .command_type
            .starts_with("mission.registry.mission.")
            && alias("mission_uid")
                .zip(alias("uid"))
                .is_some_and(|(a, b)| a != b)
        {
            return Some("conflicting mission target aliases".into());
        }
        if command.command_type == "mission.registry.mission.upsert"
            && alias("uid")
                .zip(alias("mission_id"))
                .is_some_and(|(a, b)| a != b)
        {
            return Some("conflicting mission upsert aliases".into());
        }
        let hint = optional_text(&command.args, &["mission_uid", "mission_id"]);
        if command.command_type.starts_with("checklist.") {
            if let Some(checklist) = optional_text(&command.args, &["checklist_uid"])
                .and_then(|uid| self.checklists.get(&uid))
                && hint
                    .as_ref()
                    .is_some_and(|hint| checklist.mission_uid.as_ref() != Some(hint))
            {
                return Some("mission hint differs from stored checklist scope".into());
            }
        } else if let Some(targets) = self.stored_command_missions(command)
            && hint.is_some_and(|hint| !targets.contains(&hint))
        {
            return Some("mission hint differs from stored target scope".into());
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use r3akt_profile_rch::RchSource;
    use serde_json::{Value, json};
    pub(super) fn command(kind: &str, args: Value) -> MissionCommandEnvelope {
        MissionCommandEnvelope {
            command_id: kind.into(),
            source: RchSource {
                rns_identity: "actor".into(),
                display_name: None,
            },
            timestamp: "2026-10-09T12:00:00Z".into(),
            command_type: kind.into(),
            args,
            correlation_id: None,
            topics: Vec::new(),
        }
    }
    #[test]
    fn mission_target_never_borrows_authority_from_unrelated_topic() {
        let core = RchCore::new();
        let request = command(
            "mission.registry.mission.delete",
            json!({"mission_uid":"B","topic_id":"topic-A"}),
        );
        assert_eq!(core.candidate_mission_uids(&request), vec!["B"]);
        assert!(
            core.command_scope_error(&command(
                "mission.registry.mission.delete",
                json!({"mission_uid":"B","uid":"A"})
            ))
            .is_some()
        );
    }
}

#[cfg(test)]
mod authority_regression {
    use super::tests::command;
    use super::*;
    use serde_json::json;
    #[test]
    fn scoped_mission_writer_cannot_upsert_another_mission_via_aliases() {
        let mut core = RchCore::new();
        for uid in ["A", "B"] {
            core.handle_mission_sync_command(&command(
                "mission.registry.mission.upsert",
                json!({"uid":uid,"mission_name":uid}),
            ));
        }
        core.grant_operation_right(
            "identity",
            "actor",
            "mission.registry.mission.write",
            "mission",
            "A",
        )
        .unwrap();
        core.set_authorization_required(true);
        for args in [
            json!({"uid":"B","mission_id":"A","mission_name":"stolen"}),
            json!({"uid":"B","mission_name":"stolen"}),
        ] {
            let replies =
                core.handle_mission_sync_command(&command("mission.registry.mission.upsert", args));
            assert!(
                replies
                    .iter()
                    .any(|r| r.results_field().is_some_and(|v| v["status"] == "rejected"))
            );
            assert_eq!(core.missions["B"].mission_name, "B");
        }
        let replies = core.handle_mission_sync_command(&command(
            "mission.registry.mission.upsert",
            json!({"uid":"A","mission_name":"allowed"}),
        ));
        assert!(
            !replies
                .iter()
                .any(|r| r.results_field().is_some_and(|v| v["status"] == "rejected"))
        );
        assert_eq!(core.missions["A"].mission_name, "allowed");
    }

    #[test]
    fn scoped_rights_writer_cannot_escalate_across_missions_or_globally() {
        let mut core = RchCore::new();
        for uid in ["A", "B"] {
            core.handle_mission_sync_command(&command(
                "mission.registry.mission.upsert",
                json!({"uid": uid, "mission_name": uid}),
            ));
        }
        core.handle_mission_sync_command(&command(
            "mission.registry.team.upsert",
            json!({"uid": "team-a", "team_name": "Team A", "mission_uid": "A"}),
        ));
        core.handle_mission_sync_command(&command(
            "mission.registry.team_member.upsert",
            json!({"uid": "tm-a", "team_uid": "team-a", "rns_identity": "actor"}),
        ));
        core.grant_operation_right(
            "identity",
            "actor",
            "mission.registry.team.write",
            "mission",
            "A",
        )
        .unwrap();
        core.set_authorization_required(true);

        // Cross-mission escalation with mission_uid hint "A" must be rejected.
        let cross_mission = core.handle_mission_sync_command(&command(
            "mission.registry.rights.batch.apply",
            json!({
                "mission_uid": "A",
                "mission_access_changes": [{
                    "action": "assign",
                    "mission_uid": "B",
                    "subject_type": "team_member",
                    "subject_id": "tm-a",
                    "role": "MISSION_OWNER"
                }]
            }),
        ));
        assert!(
            cross_mission
                .iter()
                .any(|r| r.results_field().is_some_and(|v| v["status"] == "rejected"))
        );

        // Global grant escalation with mission_uid hint "A" must be rejected.
        let global_grant = core.handle_mission_sync_command(&command(
            "mission.registry.rights.batch.apply",
            json!({
                "mission_uid": "A",
                "grant_changes": [{
                    "action": "grant",
                    "subject_type": "identity",
                    "subject_id": "actor",
                    "operation": "mission.registry.mission.write",
                    "scope_type": "global"
                }]
            }),
        ));
        assert!(
            global_grant
                .iter()
                .any(|r| r.results_field().is_some_and(|v| v["status"] == "rejected"))
        );

        // Same-mission A batch IS allowed.
        let same_mission = core.handle_mission_sync_command(&command(
            "mission.registry.rights.batch.apply",
            json!({
                "mission_uid": "A",
                "grant_changes": [{
                    "action": "grant",
                    "subject_type": "team_member",
                    "subject_id": "tm-a",
                    "operation": "mission.registry.log.read",
                    "scope_type": "mission",
                    "scope_id": "A"
                }]
            }),
        ));
        assert!(
            !same_mission
                .iter()
                .any(|r| r.results_field().is_some_and(|v| v["status"] == "rejected"))
        );
    }

    #[test]
    fn assign_with_asset_requires_asset_write_when_provisioning_asset() {
        let mut core = RchCore::new();
        core.handle_mission_sync_command(&command(
            "mission.registry.mission.upsert",
            json!({"uid": "A", "mission_name": "A"}),
        ));
        core.handle_mission_sync_command(&command(
            "mission.registry.team.upsert",
            json!({"uid": "team-a", "team_name": "Team A", "mission_uid": "A"}),
        ));
        core.handle_mission_sync_command(&command(
            "mission.registry.team_member.upsert",
            json!({"uid": "tm-a", "team_uid": "team-a", "rns_identity": "actor"}),
        ));
        core.grant_operation_right(
            "identity",
            "actor",
            "mission.registry.assignment.write",
            "mission",
            "A",
        )
        .unwrap();
        core.set_authorization_required(true);

        // Missing asset_uid without mission.registry.asset.write must be rejected as unauthorized.
        let rejected = core.handle_mission_sync_command(&command(
            "mission.registry.assignment.assign_with_asset",
            json!({
                "mission_uid": "A",
                "task_uid": "task-1",
                "team_member_rns_identity": "actor"
            }),
        ));
        assert!(rejected.iter().any(|r| {
            r.results_field()
                .is_some_and(|v| v["status"] == "rejected" && v["reason_code"] == "unauthorized")
        }));
    }
}
