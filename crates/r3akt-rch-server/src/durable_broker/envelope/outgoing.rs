use super::{
    ApiError, CoreMessageRecord, DeliveryMode, DurableOutboundIntent, HashSet, InboxEvent,
    OutboundMessageRecord, ProtocolEnvelope, RchCommandTransaction, RchCore, Value, json,
    normalize_identity_key, sha256_lower_hex, storage,
};

/// Not for someone banned, nor for anyone outside the operator's list.
pub(super) fn allowed(
    core: &mut RchCore,
    destination: &str,
    allowlist: Option<&HashSet<String>>,
) -> bool {
    let key = normalize_identity_key(destination);
    !core
        .identity_states()
        .iter()
        .any(|s| normalize_identity_key(&s.identity) == key && (s.is_banned || s.is_blackholed))
        && allowlist.is_none_or(|set| key.as_ref().is_some_and(|k| set.contains(k)))
}

pub(crate) fn outgoing(
    unit: &RchCommandTransaction<'_>,
    _event: &InboxEvent,
    destination: &str,
    content: &str,
    fields: Value,
    created: i64,
) -> Result<OutboundMessageRecord, ApiError> {
    let mut fields = fields;
    let sensor_policy = fields
        .as_object_mut()
        .and_then(|f| f.remove("_r3s_relay_policy"));
    let index = unit.staged_outbound_intent_count();
    let operation = sha256_lower_hex(
        format!(
            "{}:{index}:{destination}",
            unit.inbox_event_key().map_err(storage)?
        )
        .as_bytes(),
    );
    let record = OutboundMessageRecord {
        message_id: operation.clone(),
        topic_id: None,
        destination: Some(destination.into()),
        sender: "r3akt-rch-server".into(),
        content: content.into(),
        delivery_mode: DeliveryMode::Targeted,
        delivery_method: "durable_broker".into(),
        delivery_policy_reason: "inbox_application".into(),
        delivery_state: "broker_pending".into(),
        delivery_metadata: json!({"direction":"outbound","lxmf_fields":fields,"r3s_policy":sensor_policy}),
        created_ts_ms: created,
        attachments: Vec::new(),
    };
    unit.stage_outbound_intent(&DurableOutboundIntent {operation_id:operation.clone(),message:CoreMessageRecord::from(record.clone()),request:json!({"identity":"","operation_id":operation,"destination":destination,"title":"RCH","content":content,"fields":fields,"options":{"method":"direct","try_propagation_on_fail":true}})}).map_err(|error| match error {
        r3akt_rch_core::RchCoreError::InvalidPayload(reason) => ApiError::BadRequest(reason),
        error => storage(error),
    })?;
    Ok(record)
}

/// One plain-text reply to the envelope's sender (`/help`, `/time`).
pub(crate) fn reply_text(
    unit: &RchCommandTransaction<'_>,
    event: &InboxEvent,
    envelope: &ProtocolEnvelope,
    text: &str,
    published: &mut Vec<OutboundMessageRecord>,
) -> Result<(), ApiError> {
    let created = envelope.timestamp.timestamp_millis();
    let source = envelope.source.as_str();
    published.push(outgoing(unit, event, source, text, json!({}), created)?);
    Ok(())
}

/// REM stores events only from the `log_entry.upsert` command, never from the upserted
/// result event, so log entries are relayed in the REST fanout command shape.
pub(crate) fn rem_log_relay(
    unit: &mut RchCommandTransaction<'_>,
    envelope: &ProtocolEnvelope,
    event: Option<&Value>,
) -> Option<Value> {
    let event = event?;
    if !matches!(
        event["event_type"].as_str(),
        Some("mission.registry.log_entry.upserted" | "mission.log_entry.upserted")
    ) {
        return None;
    }
    let mut log = event["payload"].as_object()?.clone();
    if !log.get("callsign").is_some_and(Value::is_string) {
        let name = super::super::chat_presentation::relay_sender_label(
            unit.core_mut(),
            None,
            envelope.source.as_str(),
        );
        log.insert("callsign".into(), json!(name));
    }
    crate::rem_log_entry_command_fields(
        &log,
        "",
        &envelope.id.to_string(),
        envelope.source.as_str(),
    )
}

/// Topic subscribers learn the channel and original sender from fields; the
/// "nick > body" text stays for clients that ignore them.
pub(crate) fn topic_relay_labels(envelope: &ProtocolEnvelope) -> Value {
    if envelope.topic.as_str() == "direct" {
        return json!({});
    }
    json!({"TopicID": envelope.topic.as_str(), "SenderID": envelope.source.as_str()})
}

/// Labels a command-path business message with its own topic and the commanding sender.
pub(crate) fn label_topic_relay(message: &mut OutboundMessageRecord, envelope: &ProtocolEnvelope) {
    let (Some(topic), Some(metadata)) =
        (&message.topic_id, message.delivery_metadata.as_object_mut())
    else {
        return;
    };
    let fields = metadata.entry("lxmf_fields").or_insert_with(|| json!({}));
    if let Some(fields) = fields.as_object_mut() {
        fields.insert("TopicID".into(), json!(topic));
        fields.insert("SenderID".into(), json!(envelope.source.as_str()));
    }
}
