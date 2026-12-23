//! Single-roundtrip batched operator sensor update to avoid repeated JSON read-modify-write cycles.

use super::{MAX_ORIGINS, SensorOrigin, StoreError, get, save};
use crate::sensor::{self, OriginPosition, SensorState};
use rusqlite::{Connection, Transaction, TransactionBehavior};
use std::collections::BTreeMap;

/// Binds (if needed), updates position, sensor sample, optional source expiry, and packed
/// telemeter bytes for an operator sensor origin in a single SQLite read + write.
///
/// # Errors
/// Returns [`StoreError`] on validation failure, writer conflict, capacity overflow, or SQLite error.
#[allow(clippy::too_many_arguments)]
pub fn upsert_operator_sample(
    connection: &Connection,
    id: &str,
    writer: &str,
    kind: &str,
    label: &str,
    position: &OriginPosition,
    sensor_state: &SensorState,
    stale_at_ms: Option<u64>,
    now_ms: u64,
) -> Result<OriginPosition, StoreError> {
    if crate::marker::object_destination_hash(id).as_deref() != Ok(id)
        || crate::marker::object_destination_hash(writer).as_deref() != Ok(writer)
        || !matches!(
            kind,
            "device" | "uav" | "camera" | "fixed" | "mobile" | "vehicle"
        )
        || label.len() > 256
    {
        return Err(StoreError::Invalid("invalid origin binding"));
    }
    position.validate().map_err(StoreError::Invalid)?;
    sensor::source_time(position.fix_at_ms, now_ms).map_err(StoreError::Invalid)?;
    crate::sensor_wire::encode_value(std::slice::from_ref(sensor_state))
        .map_err(StoreError::Invalid)?;
    sensor::source_time(sensor_state.sample_at_ms, now_ms).map_err(StoreError::Invalid)?;

    let transaction = if connection.is_autocommit() {
        Some(Transaction::new_unchecked(
            connection,
            TransactionBehavior::Immediate,
        )?)
    } else {
        None
    };
    let tx = transaction.as_deref().unwrap_or(connection);

    let (mut origin, mut dirty) = if let Some(existing) = get(tx, id)? {
        if existing.writer_id != writer || existing.deleted_at_ms.is_some() {
            return Err(StoreError::Invalid("origin writer binding denied"));
        }
        (existing, false)
    } else {
        let count: i64 =
            tx.query_row("SELECT count(*) FROM r3s_sensor_origins", [], |r| r.get(0))?;
        if count >= MAX_ORIGINS {
            return Err(StoreError::Invalid("sensor origin limit reached"));
        }
        (
            SensorOrigin {
                origin_id: id.into(),
                writer_id: writer.into(),
                origin_kind: kind.into(),
                label: label.into(),
                position: None,
                sensors: BTreeMap::new(),
                sensor_expiry_ms: BTreeMap::new(),
                manifests: BTreeMap::new(),
                manifest_times: BTreeMap::new(),
                sensor_tombstones: BTreeMap::new(),
                deleted_at_ms: None,
                packed_telemeter: None,
                packed_at_ms: 0,
            },
            true,
        )
    };

    dirty |= apply_position(&mut origin, position)?;
    dirty |= apply_sensor(&mut origin, sensor_state)?;

    if let Some(expires_at_ms) = stale_at_ms {
        let expiry = crate::sensor_expiry::SensorExpiry {
            origin_id: id.into(),
            sensor_id: sensor_state.sensor_id.clone(),
            sample_at_ms: sensor_state.sample_at_ms,
            expires_at_ms,
        };
        dirty |= origin.apply_expiry(&expiry)?;
    }

    let accepted_position = origin
        .position
        .clone()
        .ok_or(StoreError::Invalid("missing accepted fix"))?;
    let packed = crate::sensor_wire::encode_packed(
        sensor_state.sample_at_ms.max(accepted_position.fix_at_ms) / 1000,
        Some(&accepted_position),
        std::slice::from_ref(sensor_state),
    )
    .map_err(StoreError::Invalid)?;
    dirty |= apply_packed(&mut origin, &packed, sensor_state.sample_at_ms)?;

    if dirty {
        save(tx, &origin)?;
    }
    if let Some(transaction) = transaction {
        transaction.commit()?;
    }
    Ok(accepted_position)
}

fn apply_position(
    origin: &mut SensorOrigin,
    position: &OriginPosition,
) -> Result<bool, StoreError> {
    if let Some(old) = &origin.position {
        if old.fix_at_ms > position.fix_at_ms {
            return Ok(false);
        }
        if old.fix_at_ms == position.fix_at_ms {
            return if old == position {
                Ok(false)
            } else {
                Err(StoreError::Invalid("conflicting equal-time origin fix"))
            };
        }
    }
    origin.position = Some(position.clone());
    Ok(true)
}

fn apply_sensor(origin: &mut SensorOrigin, state: &SensorState) -> Result<bool, StoreError> {
    if origin
        .sensor_tombstones
        .get(&state.sensor_id)
        .is_some_and(|t| *t >= state.sample_at_ms)
    {
        return Ok(false);
    }
    if let Some(old) = origin.sensors.get(&state.sensor_id) {
        if old.sample_at_ms > state.sample_at_ms {
            return Ok(false);
        }
        if old.sample_at_ms == state.sample_at_ms {
            return if old == state {
                Ok(false)
            } else {
                Err(StoreError::Invalid("conflicting equal-time sensor sample"))
            };
        }
    }
    if !origin.sensors.contains_key(&state.sensor_id) && origin.sensors.len() >= sensor::MAX_SENSORS
    {
        return Err(StoreError::Invalid("sensor limit reached"));
    }
    origin.sensor_expiry_ms.remove(&state.sensor_id);
    origin
        .sensors
        .insert(state.sensor_id.clone(), state.clone());
    Ok(true)
}

fn apply_packed(
    origin: &mut SensorOrigin,
    packed: &[u8],
    sample_at_ms: u64,
) -> Result<bool, StoreError> {
    crate::telemetry::decode_field(&serde_json::json!(packed)).map_err(StoreError::Invalid)?;
    let sensors = crate::sensor_wire::decode_packed(packed)
        .map_err(StoreError::Invalid)?
        .ok_or(StoreError::Invalid("missing sensor geometry"))?;
    if sensors.iter().any(|s| {
        origin
            .sensor_tombstones
            .get(&s.sensor_id)
            .is_some_and(|time| *time >= s.sample_at_ms)
    }) {
        return Ok(false);
    }
    let snapshot_time = sample_at_ms.max(origin.position.as_ref().map_or(0, |p| p.fix_at_ms));
    if origin.packed_at_ms >= snapshot_time {
        return Ok(false);
    }
    if let Some(position) = &origin.position {
        crate::sensor_wire::validate_position_against_packed(position, packed)
            .map_err(StoreError::Invalid)?;
    }
    origin.packed_telemeter = Some(packed.to_vec());
    origin.packed_at_ms = snapshot_time;
    Ok(true)
}
