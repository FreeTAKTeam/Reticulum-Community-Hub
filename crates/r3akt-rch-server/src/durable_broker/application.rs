use super::envelope::apply_envelope;
#[cfg(test)]
use super::open;
use super::{
    ApiError, AppState, ClientRecord, MarkerRecord, OutboundMessageRecord, SubscriberRecord,
    TopicRecord, Value, ZoneRecord, broadcast_message_event, broadcast_system_event,
    broadcast_telemetry_event, ensure_kill_switch_persistence_unlocked, json,
    normalize_identity_key, notify_markers_changed, storage, unix_now_ms,
};
#[cfg(test)]
pub(super) fn apply(state: &AppState, consumer: &str) -> Result<bool, ApiError> {
    let _quiescence = state
        .broker_work_gate
        .read()
        .map_err(|error| ApiError::Internal(error.to_string()))?;
    ensure_kill_switch_persistence_unlocked(state)?;
    let mut store = open(state)?;
    apply_with_store(state, consumer, &mut store)
}

pub(super) fn apply_with_store(
    state: &AppState,
    consumer: &str,
    store: &mut r3akt_rch_core::RchSqliteStore,
) -> Result<bool, ApiError> {
    ensure_kill_switch_persistence_unlocked(state)?;
    let Some(event) = store.next_inbox_event(consumer).map_err(storage)? else {
        return Ok(false);
    };
    if event.version != 1
        || !matches!(
            event.event_type.as_str(),
            "inbound" | "bootstrap_message" | "receipt" | "outbound"
        )
    {
        store
            .mark_inbox_upgrade_required(consumer, event.position, "unknown required event type")
            .map_err(storage)?;
        return Err(ApiError::ServiceUnavailable(format!(
            "upgrade required at inbox position {}",
            event.position
        )));
    }
    let is_inbound = matches!(event.event_type.as_str(), "inbound" | "bootstrap_message");
    let decoded_inbound = if is_inbound {
        let source = state.reticulumd_source.as_deref().ok_or_else(|| {
            ApiError::ServiceUnavailable("RCH service destination required".into())
        })?;
        Some(r3akt_transport_rns::reticulumd_event_payload_to_payloads(
            &event.payload,
            source,
        ))
    } else {
        None
    };
    // Same lock order as HTTP writers: projections precede the SQLite write reservation.
    // Outbound admission and delivery receipts only mutate `messages` and `system_events`,
    // so skip locking the other 6 projections on those hot paths.
    let mut markers = if is_inbound {
        Some(
            state
                .markers
                .write()
                .map_err(|e| ApiError::Internal(e.to_string()))?,
        )
    } else {
        None
    };
    let mut zones = if is_inbound {
        Some(
            state
                .zones
                .write()
                .map_err(|e| ApiError::Internal(e.to_string()))?,
        )
    } else {
        None
    };
    let mut clients = if is_inbound {
        Some(
            state
                .clients
                .write()
                .map_err(|e| ApiError::Internal(e.to_string()))?,
        )
    } else {
        None
    };
    let mut topics = if is_inbound {
        Some(
            state
                .topics
                .write()
                .map_err(|e| ApiError::Internal(e.to_string()))?,
        )
    } else {
        None
    };
    let mut subscribers = if is_inbound {
        Some(
            state
                .subscribers
                .write()
                .map_err(|e| ApiError::Internal(e.to_string()))?,
        )
    } else {
        None
    };
    let mut messages = state
        .messages
        .write()
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let mut system_events = state
        .system_events
        .write()
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let mut telemetry_records = if is_inbound {
        Some(
            state
                .telemetry_records
                .write()
                .map_err(|e| ApiError::Internal(e.to_string()))?,
        )
    } else {
        None
    };
    let mut unit = store
        .begin_inbox_application(consumer, &event, false)
        .map_err(storage)?;
    let mut published = Vec::new();
    let mut telemetry = Vec::new();
    let mut system_event_count = 1_usize;
    let mut received_message_id = None;
    match event.event_type.as_str() {
        "outbound" => {
            if let (Some(operation), Some(id)) = (
                event.payload.get("operation_id").and_then(Value::as_str),
                event.payload.pointer("/message/id").and_then(Value::as_str),
            ) {
                if let Some(message) = unit
                    .stage_operation_admission(operation, id)
                    .map_err(storage)?
                {
                    published.push(OutboundMessageRecord::from(message));
                }
            } else {
                unit.reject("malformed supported outbound admission event")
                    .map_err(storage)?;
            }
        }
        "receipt" => {
            if let (Some(id), Some(status)) = (
                event.payload.get("message_id").and_then(Value::as_str),
                event.payload.get("status").and_then(Value::as_str),
            ) {
                match unit.stage_broker_receipt(id, status) {
                    Ok(Some(message)) => published.push(message.into()),
                    Ok(None) => {}
                    Err(r3akt_rch_core::RchCoreError::InvalidPayload(reason)) => {
                        unit.reject(&reason).map_err(storage)?;
                    }
                    Err(error) => return Err(storage(error)),
                }
            } else {
                unit.reject("malformed supported receipt event")
                    .map_err(storage)?;
            }
        }
        "inbound" | "bootstrap_message" => {
            let message = event.payload.get("message").unwrap_or(&Value::Null);
            match decoded_inbound {
                Some(Err(error)) => unit
                    .reject(&format!("malformed supported inbound: {error}"))
                    .map_err(storage)?,
                Some(Ok(decoded)) => {
                    for (kind, diagnostics) in [
                        ("command", &decoded.command_diagnostics),
                        ("telemetry", &decoded.telemetry_diagnostics),
                    ] {
                        if diagnostics.is_empty() {
                            continue;
                        }
                        system_event_count += 1;
                        let diagnostic = diagnostics.join("; ");
                        if decoded.envelopes.is_empty() {
                            unit.reject(&diagnostic).map_err(storage)?;
                        }
                        unit.stage_system_event(&r3akt_rch_core::SystemEventRecord {
                            event_id: format!("broker:{}:{kind}s", unit.inbox_event_key().map_err(storage)?),
                            event_type: format!("lxmf_{kind}_diagnostic"),
                            message: diagnostic,
                            timestamp_ms: event.created_at.saturating_mul(1000),
                            metadata: json!({
                                "position": event.position,
                                "valid_payloads": decoded.envelopes.len(),
                                "source": message.get("source").and_then(Value::as_str).map(normalize_identity_key),
                                "message_id": message.get("id").and_then(Value::as_str),
                            }),
                        }).map_err(storage)?;
                    }
                    if let Some(first) = decoded.envelopes.first() {
                        let logical = format!(
                            "lxmf:{}",
                            message
                                .get("id")
                                .and_then(Value::as_str)
                                .unwrap_or(&first.id.to_string())
                        );
                        let immutable = json!({"source":normalize_identity_key(first.source.as_str()),"destination":message.get("destination"),"title":message.get("title"),"content":message.get("content"),"timestamp":message.get("timestamp"),"fields":message.get("fields")});
                        if unit
                            .claim_logical_input(first.source.as_str(), &logical, &immutable)
                            .map_err(storage)?
                        {
                            if event.event_type != "bootstrap_message" {
                                received_message_id =
                                    Some(logical.trim_start_matches("lxmf:").to_string());
                            }
                            for envelope in &decoded.envelopes {
                                if event.event_type != "bootstrap_message"
                                    && (matches!(&envelope.payload, super::Payload::Command(command) if command.name == "telemetry.collect")
                                        || matches!(
                                            &envelope.payload,
                                            super::Payload::TopicMessage(_)
                                        ))
                                {
                                    system_event_count += 1;
                                }
                                apply_envelope(
                                    &mut unit,
                                    &event,
                                    envelope,
                                    event.event_type == "bootstrap_message",
                                    &mut published,
                                    &mut telemetry,
                                    state.outbound_identity_allowlist.as_deref(),
                                )?;
                            }
                        }
                    }
                }
                None => {}
            }
        }
        other => {
            return Err(ApiError::ServiceUnavailable(format!(
                "upgrade required: ordered inbox paused at {} for event {other}",
                event.position
            )));
        }
    }
    let system_event = r3akt_rch_core::SystemEventRecord {
        event_id: format!("broker:{}", unit.inbox_event_key().map_err(storage)?),
        event_type: "durable_broker_handled".into(),
        message: event.event_type.clone(),
        timestamp_ms: event.created_at.saturating_mul(1000),
        metadata: broker_event_metadata(&event, &published),
    };
    unit.stage_system_event(&system_event).map_err(storage)?;
    let delta = unit.commit_delta().map_err(storage)?;
    super::super::message_residency::record_command(state, &delta);
    let markers_changed = is_inbound && delta.before.markers != delta.after.markers;
    if let Some(markers) = markers.as_mut() {
        publish_delta(
            markers,
            &delta.before.markers,
            delta.after.markers,
            |r| r.object_destination_hash.clone(),
            MarkerRecord::from,
        );
    }
    if let Some(zones) = zones.as_mut() {
        publish_delta(
            zones,
            &delta.before.zones,
            delta.after.zones,
            |r| r.zone_id.clone(),
            ZoneRecord::from,
        );
    }
    if let Some(clients) = clients.as_mut() {
        publish_delta(
            clients,
            &delta.before.clients,
            delta.after.clients,
            |r| normalize_identity_key(&r.identity).unwrap_or_else(|| r.identity.clone()),
            ClientRecord::from,
        );
    }
    if let Some(topics) = topics.as_mut() {
        publish_delta(
            topics,
            &delta.before.topics,
            delta.after.topics,
            |r| r.topic_id.clone(),
            TopicRecord::from,
        );
    }
    if let Some(subscribers) = subscribers.as_mut() {
        publish_delta(
            subscribers,
            &delta.before.subscribers,
            delta.after.subscribers,
            |r| SubscriberRecord::from(r.clone()).subscriber_id,
            SubscriberRecord::from,
        );
    }
    for record in &published {
        if let Some(existing) = messages
            .iter_mut()
            .find(|m| m.message_id == record.message_id)
        {
            *existing = record.clone();
        } else {
            messages.push(record.clone());
        }
    }
    super::super::message_residency::bound(
        state,
        &mut messages,
        &published
            .iter()
            .map(|record| record.message_id.as_str())
            .collect::<Vec<_>>(),
    )?;
    // Read only the bounded number of diagnostics staged by this input, rather
    // than decoding the presentation history on every ordinary upload/message.
    let committed_events = store
        .list_system_events_page(system_event_count.min(200), 0)
        .map_err(storage)?;
    let new_events = committed_events
        .iter()
        .filter(|event| {
            !system_events
                .iter()
                .any(|old| old.event_id == event.event_id)
        })
        .cloned()
        .collect::<Vec<_>>();
    for event in new_events.iter().rev() {
        system_events.push(event.clone());
    }
    if system_events.len() > 200 {
        let excess = system_events.len() - 200;
        system_events.drain(..excess);
    }
    if let Some(telemetry_records) = telemetry_records.as_mut() {
        for record in &telemetry {
            telemetry_records.retain(|old| {
                !old.peer_destination
                    .eq_ignore_ascii_case(&record.peer_destination)
            });
            telemetry_records.push(record.clone());
        }
    }
    drop(telemetry_records);
    drop(system_events);
    drop(messages);
    drop(subscribers);
    drop(topics);
    drop(clients);
    drop(zones);
    drop(markers);
    for event in new_events.into_iter().rev() {
        broadcast_system_event(state, &event);
    }
    for record in telemetry {
        broadcast_telemetry_event(state, &record);
    }
    for record in published {
        broadcast_message_event(state, &record);
    }
    if markers_changed {
        notify_markers_changed(state);
    }
    if let Some(message_id) = received_message_id {
        // Keep `/diagnostics/runtime` inbound receipt counters live.
        match state.reticulumd_inbound_worker_stats.write() {
            Ok(mut stats) => {
                stats.received_total = stats.received_total.saturating_add(1);
                stats.last_received_ts_ms = Some(unix_now_ms());
                stats.last_message_id = Some(message_id);
            }
            Err(error) => eprintln!("inbound diagnostics lock poisoned: {error}"),
        }
    }
    Ok(true)
}

fn publish_delta<T: Clone + PartialEq, U>(
    map: &mut std::collections::HashMap<String, U>,
    before: &[T],
    after: Vec<T>,
    key: impl Fn(&T) -> String,
    convert: impl Fn(T) -> U,
) {
    let mut prior = before
        .iter()
        .map(|record| (key(record), record))
        .collect::<std::collections::HashMap<_, _>>();
    for record in after {
        let id = key(&record);
        if prior.remove(&id) != Some(&record) {
            map.insert(id, convert(record));
        }
    }
    for id in prior.keys() {
        map.remove(id);
    }
}

/// Who and what a handled broker step was about, so the event feed can name the
/// peer instead of showing only the queue position.
fn broker_event_metadata(
    event: &r3akt_rch_core::InboxEvent,
    published: &[OutboundMessageRecord],
) -> Value {
    let payload = &event.payload;
    let text = |pointer: &str| payload.pointer(pointer).and_then(Value::as_str);
    let message_id = text("/message_id").or_else(|| text("/message/id"));
    let mut metadata = serde_json::Map::new();
    metadata.insert("position".into(), json!(event.position));
    if let Some(id) = message_id {
        metadata.insert("message_id".into(), json!(id));
    }
    if let Some(status) = text("/status") {
        metadata.insert("status".into(), json!(status));
    }
    match event.event_type.as_str() {
        "inbound" | "bootstrap_message" => {
            if let Some(source) = text("/message/source") {
                metadata.insert("source".into(), json!(normalize_identity_key(source)));
            }
        }
        "outbound" | "receipt" => {
            let destination = message_id
                .and_then(|id| published.iter().find(|record| record.message_id == id))
                .and_then(|record| record.destination.clone())
                .or_else(|| text("/message/destination").map(str::to_string));
            if let Some(destination) = destination {
                metadata.insert("destination".into(), json!(destination));
            }
        }
        _ => {}
    }
    Value::Object(metadata)
}
