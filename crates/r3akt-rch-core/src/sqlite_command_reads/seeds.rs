use super::{
    DEFAULT_LOG_MISSION_UID, IdentityAnnounceRecord, MissionCommandEnvelope,
    RECENT_ANNOUNCE_WINDOW_MS, RchCoreError, ReadSet, canonical_team_from_team_args,
    decode_msgpack, normalize_hash, normalize_topic_id, text, utc_now_ms,
};

impl ReadSet<'_> {
    #[allow(clippy::too_many_lines)]
    pub fn command(
        &mut self,
        command: &MissionCommandEnvelope,
        inactive_modes: &[String],
    ) -> Result<(), RchCoreError> {
        let r = self;
        let a = &command.args;
        let kind = command.command_type.as_str();
        let source = normalize_hash(Some(&command.source.rns_identity));
        r.load_authorization()?;
        select!(
            r,
            command_results,
            "rch_command_results",
            "command_id",
            Some(command.command_id.as_str())
        );
        select!(
            r,
            clients,
            "rch_clients",
            "identity_normalized",
            source.as_deref()
        );
        select!(
            r,
            identity_states,
            "rch_identity_states",
            "identity",
            source.as_deref()
        );
        select!(
            r,
            identity_capabilities,
            "rch_identity_capabilities",
            "identity",
            source.as_deref()
        );
        select!(
            r,
            identity_rem_modes,
            "rch_identity_rem_modes",
            "identity",
            source.as_deref()
        );
        select!(
            r,
            identity_announces,
            "rch_identity_announces",
            "normalized_destination_hash",
            source.as_deref()
        );
        select!(
            r,
            identity_announces,
            "rch_identity_announces",
            "normalized_announced_identity_hash",
            source.as_deref()
        );
        select!(
            r,
            team_members,
            "rch_team_members",
            "rns_identity_normalized",
            source.as_deref()
        );
        select!(
            r,
            team_member_client_links,
            "rch_team_member_client_links",
            "client_identity",
            source.as_deref()
        );
        let uid = text(a, &["uid"]);
        let mission = text(a, &["mission_uid", "mission_id"]);
        let team = text(a, &["team_uid", "_rem_team_uid"]);
        let member = text(a, &["team_member_uid"]);
        let task = text(a, &["task_uid"]);
        let checklist = text(a, &["checklist_uid"]);
        let template = text(a, &["template_uid", "source_template_uid"]);
        select!(r, missions, "rch_missions", "uid", mission);
        select!(r, teams, "rch_teams", "uid", team);
        select!(r, team_members, "rch_team_members", "uid", member);
        select!(r, checklist_tasks, "rch_checklist_tasks", "task_uid", task);
        select!(r, checklists, "rch_checklists", "uid", checklist);
        select!(
            r,
            checklist_templates,
            "rch_checklist_templates",
            "uid",
            template
        );
        select!(
            r,
            skills,
            "rch_skills",
            "skill_uid",
            text(a, &["skill_uid"])
        );
        select!(
            r,
            assets,
            "rch_assets",
            "asset_uid",
            text(a, &["asset_uid"])
        );
        select!(
            r,
            assignments,
            "rch_assignments",
            "assignment_uid",
            text(a, &["assignment_uid"])
        );
        select!(
            r,
            team_members,
            "rch_team_members",
            "rns_identity_normalized",
            text(a, &["team_member_rns_identity"])
                .and_then(|v| normalize_hash(Some(&v)))
                .as_deref()
        );
        let topic = text(
            a,
            &["topic_id", "TopicID", "topic_path", "TopicPath", "id", "ID"],
        )
        .and_then(|v| normalize_topic_id(Some(&v)));
        select!(r, topics, "rch_topics", "topic_id", topic.as_deref());
        select!(r, missions, "rch_missions", "topic_id", topic.as_deref());
        select!(
            r,
            subscribers,
            "rch_subscribers",
            "topic_id",
            topic.as_deref()
        );
        select!(
            r,
            clients,
            "rch_clients",
            "identity_normalized",
            text(a, &["destination", "Destination"])
                .and_then(|v| normalize_hash(Some(&v)))
                .as_deref()
        );
        if kind.starts_with("mission.registry.mission.") {
            select!(r, missions, "rch_missions", "uid", uid);
        }
        if kind.starts_with("mission.registry.team.") {
            select!(r, teams, "rch_teams", "uid", uid);
            if let Some(color) =
                canonical_team_from_team_args(a, uid.as_deref()).map(|(uid, _)| uid)
            {
                select!(r, teams, "rch_teams", "uid", Some(color));
            }
        }
        if kind.starts_with("mission.registry.team_member.") {
            select!(r, team_members, "rch_team_members", "uid", uid);
        }
        if kind.starts_with("mission.registry.asset.") {
            select!(r, assets, "rch_assets", "asset_uid", uid);
        }
        if kind.starts_with("mission.registry.skill.") {
            select!(r, skills, "rch_skills", "skill_uid", uid);
        }
        if kind.starts_with("mission.registry.log_entry.") {
            select!(
                r,
                log_entries,
                "rch_log_entries",
                "entry_uid",
                text(a, &["entry_uid", "uid"])
            );
            if mission.is_none() {
                select!(
                    r,
                    missions,
                    "rch_missions",
                    "uid",
                    Some(DEFAULT_LOG_MISSION_UID)
                );
            }
        }
        if kind.starts_with("mission.registry.mission_change.") {
            select!(
                r,
                mission_changes,
                "rch_mission_changes",
                "uid",
                text(a, &["change_uid", "uid"])
            );
        }
        if kind.starts_with("mission.registry.eam.") {
            select!(
                r,
                eam_snapshots,
                "rch_eam_snapshots",
                "eam_uid",
                text(a, &["eam_uid"])
            );
            select!(
                r,
                eam_snapshots,
                "rch_eam_snapshots",
                "callsign",
                text(a, &["callsign"])
            );
            select!(
                r,
                eam_snapshots,
                "rch_eam_snapshots",
                "team_member_uid",
                member
            );
            if kind == "mission.registry.eam.team.summary" {
                select!(r, eam_snapshots, "rch_eam_snapshots", "team_uid", team);
            }
        }
        if kind.starts_with("mission.marker.") {
            select!(
                r,
                markers,
                "rch_markers",
                "object_destination_hash",
                text(a, &["object_destination_hash"])
                    .and_then(|v| normalize_hash(Some(&v)))
                    .as_deref()
            );
        }
        select!(
            r,
            zones,
            "rch_zones",
            "zone_id",
            text(a, &["zone_id", "zone_ref"])
        );
        if let Some(zone_ids) = a.get("zone_ids").and_then(serde_json::Value::as_array) {
            for zone_id in zone_ids
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                select!(r, zones, "rch_zones", "zone_id", Some(zone_id));
            }
        }
        select!(
            r,
            markers,
            "rch_markers",
            "object_destination_hash",
            text(a, &["marker_id", "marker_ref"])
        );
        if kind.starts_with("checklist.template.") {
            select!(
                r,
                checklist_templates,
                "rch_checklist_templates",
                "uid",
                uid
            );
        }
        if kind.starts_with("checklist.") && !kind.starts_with("checklist.template.") {
            select!(r, checklists, "rch_checklists", "uid", uid);
        }
        if kind == "mission.leave" {
            select!(
                r,
                subscribers,
                "rch_subscribers",
                "node_id",
                source.as_deref()
            );
        }
        if kind == "topic.delete" {
            select!(
                r,
                file_attachments,
                "rch_file_attachments",
                "topic_id",
                topic.as_deref()
            );
        }
        if matches!(kind, "mission.message.send" | "PublishMessage")
            && topic.is_none()
            && text(a, &["destination", "Destination"]).is_none()
        {
            all!(r, clients, "rch_clients");
        }
        if kind.starts_with("rem.registry.") && kind.ends_with("peers.list") {
            let mut statement = r.connection.prepare_cached(
                "SELECT rowid,payload FROM rch_identity_announces WHERE last_seen_ts_ms>=?1",
            )?;
            let mut rows =
                statement.query([utc_now_ms().saturating_sub(RECENT_ANNOUNCE_WINDOW_MS)])?;
            while let Some(row) = rows.next()? {
                let payload: Vec<u8> = row.get(1)?;
                let record: IdentityAnnounceRecord = decode_msgpack(&payload)?;
                r.rows += 1;
                r.bytes += payload.len();
                if record.client_type.trim().eq_ignore_ascii_case("rem")
                    && r.loaded
                        .insert(("rch_identity_announces".into(), row.get(0)?))
                {
                    r.snapshot.identity_announces.push(record);
                }
            }
        }
        match kind {
            "mission.users" => {
                all!(r, clients, "rch_clients");
            }
            "mission.events.list" => {
                let mut statement = r.connection.prepare_cached(
                    "SELECT payload FROM rch_audit_events ORDER BY id DESC LIMIT 50",
                )?;
                let rows = statement.query_map([], |row| row.get::<_, Vec<u8>>(0))?;
                for row in rows {
                    let bytes = row?;
                    r.rows += 1;
                    r.bytes += bytes.len();
                    r.snapshot.audit_events.push(decode_msgpack(&bytes)?);
                }
                r.snapshot.audit_events.reverse();
            }
            "topic.list" | "ListTopic" => {
                all!(r, topics, "rch_topics");
                all!(r, subscribers, "rch_subscribers");
            }
            "mission.marker.list" => {
                all!(r, markers, "rch_markers");
            }
            "mission.zone.list" => {
                all!(r, zones, "rch_zones");
            }
            "mission.registry.mission.list" => {
                all!(r, missions, "rch_missions");
            }
            "mission.registry.team.list" => {
                all!(r, teams, "rch_teams");
            }
            "mission.registry.team_member.list" => {
                if team.is_some() {
                    select!(r, team_members, "rch_team_members", "team_uid", team);
                } else {
                    all!(r, team_members, "rch_team_members");
                }
            }
            "mission.registry.rights.subjects.list" => {
                all!(r, team_members, "rch_team_members");
            }
            "mission.registry.asset.list" => {
                if let Some(key) = member {
                    select!(
                        r,
                        assets,
                        "rch_assets",
                        "team_member_uid",
                        Some(key.as_str())
                    );
                } else {
                    all!(r, assets, "rch_assets");
                }
            }
            "mission.registry.skill.list" => {
                all!(r, skills, "rch_skills");
            }
            "mission.registry.team_member_skill.list" => {
                if let Some(key) = text(a, &["team_member_rns_identity"]) {
                    select!(
                        r,
                        team_member_skills,
                        "rch_team_member_skills",
                        "team_member_rns_identity",
                        Some(key.as_str())
                    );
                } else {
                    all!(r, team_member_skills, "rch_team_member_skills");
                }
            }
            "mission.registry.task_skill_requirement.list" => {
                if let Some(key) = task {
                    select!(
                        r,
                        task_skill_requirements,
                        "rch_task_skill_requirements",
                        "task_uid",
                        Some(key.as_str())
                    );
                } else {
                    all!(r, task_skill_requirements, "rch_task_skill_requirements");
                }
            }
            "mission.registry.assignment.list" => {
                if let Some(id) = mission.as_deref() {
                    select!(r, assignments, "rch_assignments", "mission_uid", Some(id));
                } else if let Some(id) = task.as_deref() {
                    select!(r, assignments, "rch_assignments", "task_uid", Some(id));
                } else {
                    all!(r, assignments, "rch_assignments");
                }
            }
            "mission.registry.eam.list" => {
                if let Some(key) = team {
                    select!(
                        r,
                        eam_snapshots,
                        "rch_eam_snapshots",
                        "team_uid",
                        Some(key.as_str())
                    );
                } else {
                    all!(r, eam_snapshots, "rch_eam_snapshots");
                }
            }
            "mission.registry.mission_change.list" => {
                if mission.is_some() {
                    select!(
                        r,
                        mission_changes,
                        "rch_mission_changes",
                        "mission_uid",
                        mission
                    );
                } else {
                    all!(r, mission_changes, "rch_mission_changes");
                }
            }
            "mission.registry.log_entry.list" => {
                if mission.is_some() {
                    select!(r, log_entries, "rch_log_entries", "mission_uid", mission);
                } else {
                    all!(r, log_entries, "rch_log_entries");
                }
            }
            "mission.registry.rights.mission_access.list" => {
                if mission.is_some() {
                    select!(
                        r,
                        mission_access_assignments,
                        "rch_mission_access_assignments",
                        "mission_uid",
                        mission
                    );
                } else {
                    all!(
                        r,
                        mission_access_assignments,
                        "rch_mission_access_assignments"
                    );
                }
            }
            "checklist.template.list" => {
                all!(r, checklist_templates, "rch_checklist_templates");
            }
            "checklist.list.active" => {
                if mission.is_some() {
                    select!(r, checklists, "rch_checklists", "mission_uid", mission);
                } else {
                    all!(r, checklists, "rch_checklists");
                }
            }
            _ => {}
        }
        r.supplemental_seeds(command, inactive_modes)?;
        r.dependencies(kind, a)
    }
}
