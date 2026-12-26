//! Times the storage paths a busy hub repeats: opening, durable commits, receipts and searches.
use r3akt_rch_core::{
    DeliveryMode, DurableOutboundIntent, IdentityAnnounceRecord, IdentityDirectoryQuery,
    IdentityStateRecord, MessageRecord, RchSqliteStore,
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

type Failure = Box<dyn std::error::Error>;
type Report = serde_json::Map<String, Value>;

fn percentiles(mut samples: Vec<Duration>) -> Value {
    samples.sort_unstable();
    let at = |percent: usize| samples[(samples.len() - 1) * percent / 100].as_micros();
    json!({"p50_us": at(50), "p95_us": at(95), "samples": samples.len()})
}

fn time(
    count: usize,
    mut work: impl FnMut(usize) -> Result<(), Failure>,
) -> Result<Value, Failure> {
    let mut samples = Vec::with_capacity(count);
    for index in 0..count {
        let started = Instant::now();
        work(index)?;
        samples.push(started.elapsed());
    }
    Ok(percentiles(samples))
}

fn message(id: &str, content: String) -> MessageRecord {
    MessageRecord {
        message_id: id.into(),
        topic_id: None,
        destination: Some("peer".into()),
        sender: "northbound".into(),
        content,
        delivery_mode: DeliveryMode::Fanout,
        delivery_method: "durable_broker".into(),
        delivery_policy_reason: "sdk_owned".into(),
        delivery_state: "broker_pending".into(),
        delivery_metadata: json!({}),
        created_ts_ms: 1,
        attachments: vec![],
    }
}

fn main() -> Result<(), Failure> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [path, announces] = args.as_slice() else {
        return Err("usage: storage_latency_probe <new-db> <announce-count>".into());
    };
    let announces = announces.parse::<usize>()?;
    if std::path::Path::new(path).exists() {
        return Err("probe output must be a new database".into());
    }
    let mut store = RchSqliteStore::open(path)?;
    store.enable_durable_inbox()?;
    let mut report = Report::new();
    connections(&store, path, &mut report)?;
    commits(&mut store, path, &mut report)?;
    directory(&mut store, announces, &mut report)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn connections(store: &RchSqliteStore, path: &str, report: &mut Report) -> Result<(), Failure> {
    report.insert(
        "open_and_read".into(),
        time(300, |_| {
            RchSqliteStore::open(path)?.message_by_id("missing")?;
            Ok(())
        })?,
    );
    report.insert(
        "reuse_and_read".into(),
        time(300, |_| {
            if !store.is_reusable()? {
                return Err("the connection was not reusable".into());
            }
            store.message_by_id("missing")?;
            Ok(())
        })?,
    );

    Ok(())
}

fn commits(store: &mut RchSqliteStore, path: &str, report: &mut Report) -> Result<(), Failure> {
    let mut largest_wal = 0;
    let commits = time(400, |index| {
        store.upsert_message(&message(&format!("commit-{index}"), "x".repeat(4096)))?;
        largest_wal = largest_wal.max(std::fs::metadata(format!("{path}-wal"))?.len());
        Ok(())
    })?;
    report.insert("durable_commit".into(), commits);
    report.insert("largest_wal_bytes".into(), json!(largest_wal));

    let unit = store.begin_outbound_application()?;
    for index in 0..256 {
        unit.stage_outbound_intent(&DurableOutboundIntent {
            operation_id: format!("operation-{index:03}"),
            message: message("fanout", "x".repeat(4096)),
            request: json!({"destination": format!("peer-{index}"), "content": "x".repeat(4096)}),
        })?;
    }
    unit.commit()?;
    for index in 0..256 {
        store.record_broker_admission(&format!("operation-{index:03}"), &format!("d{index}"))?;
    }
    let receipts = time(256, |index| {
        let unit = store.begin_outbound_application()?;
        unit.stage_broker_receipt(&format!("d{index}"), "delivered")?;
        unit.commit()?;
        Ok(())
    })?;
    report.insert("receipt_of_256_recipients".into(), receipts);

    Ok(())
}

fn directory(
    store: &mut RchSqliteStore,
    announces: usize,
    report: &mut Report,
) -> Result<(), Failure> {
    let started = Instant::now();
    for start in (0..announces).step_by(5000) {
        let end = announces.min(start + 5000);
        let states = (start..end)
            .map(|index| IdentityStateRecord {
                identity: format!("identity{index:07}"),
                is_banned: false,
                is_blackholed: false,
                updated_ts_ms: 1,
            })
            .collect::<Vec<_>>();
        store.upsert_identity_states(&states)?;
        let records = (start..end)
            .map(|index| {
                Ok(IdentityAnnounceRecord {
                    destination_hash: format!("destination{index:07}"),
                    announced_identity_hash: Some(format!("identity{index:07}")),
                    display_name: Some(format!("Peer {index}")),
                    source_interface: Some("destination".into()),
                    announce_capabilities: vec!["r3akt".into()],
                    client_type: "rem".into(),
                    first_seen_ts_ms: 1,
                    last_seen_ts_ms: i64::try_from(index)?,
                })
            })
            .collect::<Result<Vec<_>, Failure>>()?;
        store.upsert_identity_announces(&records)?;
    }
    report.insert(
        "announce_upsert_ms".into(),
        json!(started.elapsed().as_millis()),
    );
    for (name, search) in [
        ("search_by_name", "peer 777"),
        ("search_by_destination", "destination00777"),
        ("search_without_match", "nobody-has-this"),
    ] {
        let mut total = 0;
        let mut timing = time(20, |_| {
            total = store
                .load_identity_directory_page(
                    &IdentityDirectoryQuery {
                        limit: 50,
                        search: Some(search.into()),
                        ..Default::default()
                    },
                    &[],
                )?
                .total;
            Ok(())
        })?;
        timing["matches"] = json!(total);
        report.insert(name.into(), timing);
    }
    let destinations = (0..5000)
        .map(|index| format!("destination{:07}", index * 2))
        .collect::<Vec<_>>();
    report.insert(
        "missing_count_of_5000".into(),
        time(20, |_| {
            store.missing_identity_announce_count(&destinations)?;
            Ok(())
        })?,
    );
    Ok(())
}
