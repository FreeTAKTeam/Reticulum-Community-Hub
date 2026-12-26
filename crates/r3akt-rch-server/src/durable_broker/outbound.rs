#[cfg(test)]
use super::open;
use super::{
    ApiError, AppState, CoreMessageRecord, DurableOutboundIntent, Lane, OutboundMessageRecord,
    RchCommandTransaction, SystemEventRecord, Value, broadcast_message_event,
    broadcast_system_event, broker, commit_order, commit_order::CommitOrder,
    ensure_kill_switch_persistence_unlocked, json, merge_delivery_metadata, new_system_event,
    open_pooled, outbound_destination_text_only, outbound_destinations, outbound_identity_allowed,
    outbound_lxmf_content, outbound_lxmf_fields, outbound_lxmf_title, plane, publish_system_events,
    sha256_lower_hex, storage, wake,
};
#[cfg(test)]
pub(crate) fn dispatch(state: &AppState) -> Result<bool, ApiError> {
    let _quiescence = state
        .broker_work_gate
        .read()
        .map_err(|error| ApiError::Internal(error.to_string()))?;
    ensure_kill_switch_persistence_unlocked(state)?;
    let mut store = open(state)?;
    dispatch_with_store(state, &mut store)
}

pub(super) fn dispatch_with_store(
    state: &AppState,
    store: &mut r3akt_rch_core::RchSqliteStore,
) -> Result<bool, ApiError> {
    ensure_kill_switch_persistence_unlocked(state)?;
    let Some(intent) = store.pending_broker_intent().map_err(storage)? else {
        return Ok(false);
    };
    let destination = intent
        .request
        .get("destination")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::Internal("intent lacks destination".into()))?
        .to_string();
    if !outbound_identity_allowed(state, &destination, &destination) {
        reject_dispatch(
            state,
            store,
            &intent.operation_id,
            "current destination authorization rejected this intent",
        )?;
        return Ok(true);
    }
    if !super::sensor_telemetry::dispatch_allowed(
        store,
        &destination,
        intent.request.get("fields").unwrap_or(&Value::Null),
        intent
            .message
            .delivery_metadata
            .get("r3s_policy")
            .unwrap_or(&Value::Null),
        state.outbound_identity_allowlist.as_deref(),
    )? {
        reject_dispatch(
            state,
            store,
            &intent.operation_id,
            "sensor source, team or snapshot is no longer current",
        )?;
        return Ok(true);
    }
    if !crate::video::still_current(store, &destination, &intent.message.delivery_metadata)? {
        reject_dispatch(
            state,
            store,
            &intent.operation_id,
            "the video stream or its team has changed since",
        )?;
        return Ok(true);
    }
    let plane = plane(state)?;
    let receipt = plane
        .broker_reconcile(broker::ReconcileRequest {
            identity: String::new(),
            operation_id: intent.operation_id.clone(),
        })
        .map_err(|e| ApiError::ServiceUnavailable(e.to_string()))?;
    let receipt = match receipt {
        Some(receipt) => receipt,
        None => match plane.broker_admit(
            serde_json::from_value(intent.request)
                .map_err(|e| ApiError::Internal(e.to_string()))?,
        ) {
            Ok(receipt) => receipt,
            Err(r3akt_transport_rns::TransportError::Sdk { code, message, .. })
                if code.starts_with("SDK_VALIDATION_")
                    || matches!(
                        code.as_str(),
                        "SDK_SECURITY_SOURCE_FORBIDDEN"
                            | "SDK_SECURITY_IDENTITY_FORBIDDEN"
                            | "SDK_BROKER_OPERATION_CONFLICT"
                    ) =>
            {
                reject_dispatch(
                    state,
                    store,
                    &intent.operation_id,
                    &format!("{code}: {message}"),
                )?;
                return Ok(true);
            }
            Err(error) => return Err(ApiError::ServiceUnavailable(error.to_string())),
        },
    };
    let order = commit_order::begin(state)?;
    let record = OutboundMessageRecord::from(
        store
            .record_broker_admission(&receipt.operation_id, &receipt.message_id)
            .map_err(storage)?,
    );
    publish_message(state, order, &record)?;
    Ok(true)
}

/// Python RCH accepts a northbound send that has no authorized recipients and
/// records it as failed with `drop_reason: no_recipients`; keep that contract.
fn record_without_recipients(
    state: &AppState,
    mut message: OutboundMessageRecord,
) -> Result<OutboundMessageRecord, ApiError> {
    message.delivery_method = "durable_broker".into();
    message.delivery_state = "failed".into();
    merge_delivery_metadata(
        &mut message.delivery_metadata,
        json!({"dispatch_status":"failed","drop_reason":"no_recipients","acked":false,"fanout_count":0,"targeted_recipient_count":0,"receipt_pending":false,"retry_scheduled":false}),
    );
    let failed = new_system_event(
        "message_failed",
        "Message failed",
        json!({
            "message_id": message.message_id,
            "topic_id": message.topic_id,
            "destination": message.destination,
            "drop_reason": "no_recipients",
        }),
    );
    commit_queued(state, |unit| {
        unit.stage_message(&CoreMessageRecord::from(message.clone()))
            .map_err(storage)?;
        Ok(((), vec![message.clone()], vec![failed]))
    })?;
    Ok(message)
}

/// Northbound and inbound-generated replies share the same persisted operation admission owner.
pub(crate) fn queue_northbound(
    state: &AppState,
    message: OutboundMessageRecord,
) -> Result<OutboundMessageRecord, ApiError> {
    let _quiescence = state
        .broker_work_gate
        .read()
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    ensure_kill_switch_persistence_unlocked(state)?;
    let destinations = outbound_destinations(state, &message)?;
    if destinations.is_empty() {
        return record_without_recipients(state, message);
    }
    let destinations = destinations
        .into_iter()
        .map(|destination| {
            let text_only = outbound_destination_text_only(state, &destination);
            (destination, text_only)
        })
        .collect::<Vec<_>>();
    commit_queued(state, |unit| {
        let message = stage_business_message(unit, message, destinations)?;
        Ok((message.clone(), vec![message], Vec::new()))
    })
}

/// Saves a change and queues the messages that tell about it, all or nothing.
/// Each message goes to its own destination.
pub(crate) fn queue_with_change<T>(
    state: &AppState,
    change: impl FnOnce(
        &mut RchCommandTransaction<'_>,
    ) -> Result<(T, Vec<OutboundMessageRecord>), ApiError>,
) -> Result<T, ApiError> {
    let _quiescence = state
        .broker_work_gate
        .read()
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    ensure_kill_switch_persistence_unlocked(state)?;
    commit_queued(state, |unit| {
        let (outcome, queued) = change(unit)?;
        let queued = queued
            .into_iter()
            .map(|message| {
                let destinations = message.destination.iter().map(|d| (d.clone(), false));
                let destinations = destinations.collect();
                stage_business_message(unit, message, destinations)
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok((outcome, queued, Vec::new()))
    })
}

/// Commits staged messages together with their `message_sent` events and any further events,
/// then publishes them and wakes the dispatch lane.
fn commit_queued<T>(
    state: &AppState,
    stage: impl FnOnce(
        &mut RchCommandTransaction<'_>,
    ) -> Result<(T, Vec<OutboundMessageRecord>, Vec<SystemEventRecord>), ApiError>,
) -> Result<T, ApiError> {
    let order = commit_order::begin(state)?;
    let mut store = open_pooled(state)?;
    let mut unit = store.begin_outbound_application().map_err(storage)?;
    let (outcome, queued, further) = stage(&mut unit)?;
    let mut events = queued.iter().map(message_sent_event).collect::<Vec<_>>();
    events.extend(further);
    for event in &events {
        unit.stage_system_event(event).map_err(storage)?;
    }
    unit.commit().map_err(storage)?;
    drop(store);
    let touched: Vec<&str> = queued.iter().map(|m| m.message_id.as_str()).collect();
    let mut messages = commit_order::write(&state.messages)?;
    messages.extend(queued.iter().cloned());
    super::super::message_residency::bound(state, &mut messages, &touched)?;
    drop(messages);
    publish_system_events(state, &events)?;
    drop(order);
    wake(state, Lane::Dispatch);
    for message in &queued {
        broadcast_message_event(state, message);
    }
    for event in &events {
        broadcast_system_event(state, event);
    }
    Ok(outcome)
}

/// Shows a message that was just committed again.
fn publish_message(
    state: &AppState,
    order: CommitOrder<'_>,
    record: &OutboundMessageRecord,
) -> Result<(), ApiError> {
    let mut messages = commit_order::write(&state.messages)?;
    if let Some(existing) = messages
        .iter_mut()
        .find(|m| m.message_id == record.message_id)
    {
        *existing = record.clone();
    } else {
        messages.push(record.clone());
    }
    super::super::message_residency::bound(state, &mut messages, &[&record.message_id])?;
    drop(messages);
    drop(order);
    broadcast_message_event(state, record);
    Ok(())
}

/// Python RCH logs `message_sent` for every recorded outbound message.
fn message_sent_event(message: &OutboundMessageRecord) -> SystemEventRecord {
    new_system_event(
        "message_sent",
        "Message sent from hub",
        json!({
            "message_id": message.message_id,
            "topic_id": message.topic_id,
            "destination": message.destination,
            "delivery_method": message.delivery_method,
            "delivery_state": message.delivery_state,
        }),
    )
}

pub(super) fn stage_business_message(
    unit: &RchCommandTransaction<'_>,
    mut message: OutboundMessageRecord,
    destinations: Vec<(String, bool)>,
) -> Result<OutboundMessageRecord, ApiError> {
    if destinations.is_empty() {
        return Err(ApiError::BadRequest(
            "no authorized delivery recipients".into(),
        ));
    }
    let fields = outbound_lxmf_fields(
        &message,
        message
            .delivery_metadata
            .get("lxmf_fields")
            .cloned()
            .unwrap_or_else(|| json!({})),
    );
    let title = outbound_lxmf_title(&message);
    let content = outbound_lxmf_content(&message);
    let bytes = fields
        .to_string()
        .len()
        .saturating_add(title.len())
        .saturating_add(content.len())
        .saturating_add(4096);
    if destinations
        .len()
        .saturating_add(unit.staged_outbound_intent_count())
        > 256
        || bytes.saturating_mul(destinations.len()) > 32 * 1024 * 1024
    {
        return Err(ApiError::BadRequest(
            "durable northbound fanout count/byte limit exceeded before admission".into(),
        ));
    }
    let title = title.to_owned();
    let content = content.to_owned();
    message.delivery_method = "durable_broker".into();
    message.delivery_state = "broker_pending".into();
    merge_delivery_metadata(
        &mut message.delivery_metadata,
        json!({"dispatch_status":"broker_pending","receipt_pending":!destinations.is_empty(),"retry_scheduled":false,"reticulumd_dispatch_count":0,"acked":false}),
    );
    unit.stage_message(&CoreMessageRecord::from(message.clone()))
        .map_err(storage)?;
    for (destination, text_only) in destinations {
        let operation =
            sha256_lower_hex(format!("northbound:{}:{destination}", message.message_id).as_bytes());
        let mut fields = fields.clone();
        if text_only && let Some(fields) = fields.as_object_mut() {
            for key in ["5", "0x05", "attachments", "FIELD_ATTACHMENTS"] {
                fields.remove(key);
            }
        }
        let intent = DurableOutboundIntent {
            operation_id: operation.clone(),
            message: CoreMessageRecord::from(message.clone()),
            request: json!({"identity":"","operation_id":operation,"destination":destination,"title":title,"content":content,"fields":fields,"options":{"method":"direct","try_propagation_on_fail":true}}),
        };
        unit.stage_outbound_intent(&intent)
            .map_err(|error| match error {
                r3akt_rch_core::RchCoreError::InvalidPayload(reason) => {
                    ApiError::BadRequest(reason)
                }
                error => storage(error),
            })?;
    }
    Ok(message)
}

fn reject_dispatch(
    state: &AppState,
    store: &mut r3akt_rch_core::RchSqliteStore,
    operation: &str,
    reason: &str,
) -> Result<(), ApiError> {
    let order = commit_order::begin(state)?;
    let record = OutboundMessageRecord::from(
        store
            .reject_broker_intent(operation, reason)
            .map_err(storage)?,
    );
    publish_message(state, order, &record)?;
    Ok(())
}
