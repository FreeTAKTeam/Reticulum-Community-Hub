//! `/telemetry/stream`: live telemetry for the map, plus a `markers.changed`
//! signal after any marker write so map clients refetch markers immediately.

use super::{
    ApiError, AppState, Message, SocketAddr, TelemetryRecord, Value, WS_INACTIVITY_TIMEOUT,
    WS_PING_INTERVAL, WebSocket, WsBroadcastKind, authenticate_socket, broadcast,
    close_inactive_socket, json, normalize_optional_text, parse_ws_json, pending,
    record_ws_dropped_oldest, reset_ws_inactivity_timeout, send_bad_request, send_ws_json,
    send_ws_json_best_effort, telemetry_entries_for_query, telemetry_payload,
    topic_subscriber_destinations, ws_error, ws_message, ws_ping_message,
};

/// Tells `/telemetry/stream` followers that markers changed.
pub(crate) fn notify_markers_changed(state: &AppState) {
    // `send` fails only when no map is subscribed, which is not an error.
    let _no_map_open = state.marker_events.send(()).is_err();
}

pub(super) async fn handle_telemetry_socket(
    mut socket: WebSocket,
    state: AppState,
    client_addr: Option<SocketAddr>,
) {
    if !authenticate_socket(&mut socket, &state, client_addr).await {
        return;
    }

    let mut allowed_destinations: Option<std::collections::HashSet<String>> = None;
    let mut event_receiver: Option<broadcast::Receiver<TelemetryRecord>> = None;
    let mut marker_receiver: Option<broadcast::Receiver<()>> = None;
    let mut ping_interval = tokio::time::interval(WS_PING_INTERVAL);
    ping_interval.tick().await;
    let mut inactivity_timeout = Box::pin(tokio::time::sleep(WS_INACTIVITY_TIMEOUT));

    loop {
        tokio::select! {
            _ = ping_interval.tick() => {
                if send_ws_json(&mut socket, ws_ping_message()).await.is_err() {
                    break;
                }
            }
            _ = &mut inactivity_timeout => {
                close_inactive_socket(&mut socket).await;
                break;
            }
            inbound = socket.recv() => {
                let Some(Ok(message)) = inbound else {
                    break;
                };
                reset_ws_inactivity_timeout(&mut inactivity_timeout);
                let Message::Text(payload) = message else {
                    continue;
                };
                let Ok(parsed) = parse_ws_json(&payload) else {
                    send_bad_request(&mut socket, "WebSocket payload must be a JSON object").await;
                    continue;
                };
                let message_type = parsed
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                match message_type {
                    "telemetry.subscribe" => {
                        let data = parsed.get("data").and_then(Value::as_object);
                        let Some(since) = data
                            .and_then(|value| value.get("since"))
                            .and_then(Value::as_i64) else {
                                send_bad_request(
                                    &mut socket,
                                    "Telemetry subscription requires a numeric 'since' field",
                                )
                                .await;
                                continue;
                            };
                        let topic_id = normalize_optional_text(
                            data.and_then(|value| value.get("topic_id"))
                                .and_then(Value::as_str)
                                .map(str::to_string),
                        );
                        let follow = data
                            .and_then(|value| value.get("follow"))
                            .and_then(Value::as_bool)
                            .unwrap_or(true);
                        match telemetry_entries_for_query(&state, since, topic_id.clone()) {
                            Ok(entries) => {
                                if let Some(topic_id) = topic_id.as_deref() {
                                    allowed_destinations = match topic_subscriber_destinations(&state, topic_id) {
                                        Ok(destinations) => Some(destinations.into_iter().collect()),
                                        Err(error) => {
                                            send_ws_json_best_effort(
                                                &mut socket,
                                                ws_error("service_unavailable", &error.to_string()),
                                            )
                                            .await;
                                            None
                                        }
                                    };
                                } else {
                                    allowed_destinations = None;
                                }
                                event_receiver = follow.then(|| state.telemetry_events.subscribe());
                                marker_receiver = follow.then(|| state.marker_events.subscribe());
                                send_ws_json_best_effort(
                                    &mut socket,
                                    ws_message("telemetry.snapshot", json!({"entries": entries})),
                                )
                                .await;
                            }
                            Err(ApiError::NotFound(detail)) => {
                                send_ws_json_best_effort(&mut socket, ws_error("not_found", &detail)).await;
                            }
                            Err(ApiError::BadRequest(detail)) => {
                                send_bad_request(&mut socket, &detail).await;
                            }
                            Err(error) => {
                                send_ws_json_best_effort(
                                    &mut socket,
                                    ws_error("service_unavailable", &error.to_string()),
                                )
                                .await;
                            }
                        }
                    }
                    "pong" => {}
                    _ => {
                        send_bad_request(&mut socket, "Unsupported message").await;
                    }
                }
            }
            event = async {
                match event_receiver.as_mut() {
                    Some(receiver) => receiver.recv().await,
                    None => pending().await,
                }
            } => {
                let record = match event {
                    Ok(record) => record,
                    Err(broadcast::error::RecvError::Lagged(dropped)) => {
                        record_ws_dropped_oldest(&state, WsBroadcastKind::Telemetry, dropped);
                        continue;
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                };
                if !telemetry_matches_subscription(&record, allowed_destinations.as_ref()) {
                    continue;
                }
                send_ws_json_best_effort(
                    &mut socket,
                    ws_message("telemetry.update", json!({"entry": telemetry_payload(record)})),
                )
                .await;
            }
            changed = async {
                match marker_receiver.as_mut() {
                    Some(receiver) => receiver.recv().await,
                    None => pending().await,
                }
            } => {
                // A lagged receiver missed only duplicate signals: still one refetch.
                if matches!(changed, Err(broadcast::error::RecvError::Closed)) {
                    break;
                }
                send_ws_json_best_effort(&mut socket, ws_message("markers.changed", json!({}))).await;
            }
        }
    }
}

fn telemetry_matches_subscription(
    record: &TelemetryRecord,
    allowed_destinations: Option<&std::collections::HashSet<String>>,
) -> bool {
    allowed_destinations.is_none_or(|destinations| destinations.contains(&record.peer_destination))
}
