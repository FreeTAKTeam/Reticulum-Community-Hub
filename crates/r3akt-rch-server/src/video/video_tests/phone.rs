//! What a phone gets when it asks over LXMF, from its message to the answer.
use super::*;
use crate::video::phone::answer;

pub(super) struct Phones {
    pub setup: Setup,
    asked: std::cell::Cell<u32>,
}

impl Phones {
    pub async fn new() -> Self {
        let mut setup = Setup::new().await;
        setup.state = setup
            .state
            .clone()
            .with_test_reticulumd_source("local-destination");
        setup.state.enable_durable_consumer().expect("consumer");
        Self {
            setup,
            asked: std::cell::Cell::new(0),
        }
    }

    pub async fn stream(&self, name: &str, team: &str) -> String {
        let body = json!({"name": name, "teamUid": team});
        let call = self.setup.call(Method::POST, "/Video/Streams", Some(body));
        let (status, stream) = call.await;
        assert_eq!(status, StatusCode::CREATED, "{stream}");
        stream["streamId"].as_str().expect("id").to_owned()
    }

    pub async fn live(&self, stream_id: &str) {
        let path = format!("r3v-{stream_id}");
        self.setup.media.lock().expect("media").live.insert(path);
        self.setup.pass().await;
    }

    /// Everything that waits for the broker with a command's result in it.
    fn results(&self) -> Vec<(String, Value)> {
        let path = self.setup.state.sqlite_path.as_deref().expect("path");
        let connection = rusqlite::Connection::open(path).expect("database");
        let mut statement = connection
            .prepare("SELECT payload FROM rch_broker_dispatch WHERE state='pending' ORDER BY rowid")
            .expect("query");
        let payloads = statement
            .query_map([], |row| row.get::<_, String>(0))
            .expect("rows");
        payloads
            .filter_map(|payload| {
                let intent: Value = serde_json::from_str(&payload.expect("row")).expect("json");
                let request = &intent["request"];
                let result = request["fields"].get("10")?.clone();
                Some((request["destination"].as_str()?.to_owned(), result))
            })
            .collect()
    }

    /// Sends a command as a phone does, and lets the hub answer it.
    pub async fn ask(&self, phone: &str, kind: &str, args: Value) -> Value {
        self.asked.set(self.asked.get() + 1);
        let id = format!("ask-{}", self.asked.get());
        let before = self.results().len();
        let message = json!({
            "id": id, "source": phone, "destination": "local-destination", "direction": "in",
            "fields": {crate::FIELD_COMMANDS.to_string(): [{
                "command_id": id, "command_type": kind, "args": args,
                "source": {"rns_identity": phone}, "timestamp": "2026-12-25T08:00:00Z",
            }]},
        });
        let state = self.setup.state.clone();
        tokio::task::spawn_blocking(move || {
            crate::durable_broker::apply_inbound_messages_for_test(&state, &[message])
                .expect("inbound");
            let mut plays = state.video.phones.take_for_test();
            while let Ok(request) = plays.try_recv() {
                answer(&state, &request).expect("answer");
            }
            state.video.phones.give_back(plays);
        })
        .await
        .expect("apply");
        let mut answers = self.results().split_off(before);
        assert_eq!(answers.len(), 1, "one answer: {answers:?}");
        let (to, result) = answers.remove(0);
        assert_eq!(to, phone, "to the phone that asked, and no other");
        assert_eq!(result["command_id"], id);
        result
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_lists_the_live_videos_of_its_team() {
    let phones = Phones::new().await;
    let other_team = r3akt_profile_rch::teams::CANONICAL_TEAMS[1].0;
    let drone = phones.stream("Drone 1", TEAM).await;
    let binox = phones.stream("Binox", TEAM).await;
    let idle = phones.stream("Idle", TEAM).await;
    let hidden = phones.stream("Hidden", other_team).await;
    for stream in [&drone, &binox, &hidden] {
        phones.live(stream).await;
    }
    let result = phones.ask(PHONE, "mission.video.list", json!({})).await;
    let list = &result["result"];
    assert_eq!((&list["status"], &list["total"]), (&json!("ok"), &json!(2)));
    let text = list.to_string();
    assert!(text.contains(&drone) && text.contains(&binox), "{text}");
    assert!(!text.contains(&idle) && !text.contains(&hidden), "{text}");
    let item = list["items"].as_array().expect("items").iter();
    let item = item.clone().find(|item| item["stream_id"] == drone);
    let item = item.expect("drone").as_object().expect("item");
    assert_eq!(
        (&item["name"], &item["revision"], &item["valid_for_minutes"]),
        (&json!("Drone 1"), &json!(1), &json!(30))
    );
    assert_eq!(
        item.len(),
        5,
        "no key, address, device or operator: {item:?}"
    );

    // A phone of another team sees only its own, and one of no team nothing.
    let result = phones
        .ask(OTHER_TEAM_PHONE, "mission.video.list", json!({}))
        .await;
    assert_eq!(result["result"]["total"], 1);
    assert_eq!(result["result"]["items"][0]["stream_id"], hidden);
    let stranger = "99999999999999999999999999999999";
    let result = phones.ask(stranger, "mission.video.list", json!({})).await;
    assert_eq!(result["result"]["total"], 0);

    // A stopped video leaves the list at once.
    let stop = format!("/Video/Streams/{drone}/Stop");
    phones.setup.call(Method::POST, &stop, None).await;
    let result = phones.ask(PHONE, "mission.video.list", json!({})).await;
    assert_eq!(result["result"]["total"], 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_list_stays_small_enough_for_a_radio() {
    let phones = Phones::new().await;
    for number in 0..10 {
        let name = format!("A name of 24 bytes : {number:03}");
        let stream = phones.stream(&name, TEAM).await;
        phones.live(&stream).await;
    }
    let result = phones.ask(PHONE, "mission.video.list", json!({})).await;
    assert_eq!(result["result"]["total"], 10);
    assert_eq!(
        result["result"]["items"].as_array().expect("items").len(),
        8
    );
    let bytes = rmp_serde::to_vec_named(&json!({"10": result})).expect("bytes");
    assert!(bytes.len() < 1_300, "{} bytes", bytes.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_watches_only_what_its_team_may_see() {
    let phones = Phones::new().await;
    let drone = phones.stream("Drone 1", TEAM).await;
    let play = |offer: &str| json!({"stream_id": drone, "offer": offer});
    let refused = |result: &Value, code: &str| {
        assert_eq!(result["status"], "rejected", "{result}");
        assert_eq!(result["reason_code"], code, "{result}");
    };
    let result = phones.ask(PHONE, "mission.video.play", play(OFFER)).await;
    refused(&result, "not_live");

    phones.live(&drone).await;
    let result = phones.ask(PHONE, "mission.video.play", play(OFFER)).await;
    assert_eq!(result["result"]["status"], "ok", "{result}");
    assert_eq!(result["result"]["answer"], "v=0 answer");
    assert_eq!(result["result"]["stream_id"], drone);
    let sessions = || phones.setup.media.lock().expect("media").sessions.len();
    assert_eq!(sessions(), 1);

    // For another team it looks like a video that does not exist.
    let hidden = phones
        .ask(OTHER_TEAM_PHONE, "mission.video.play", play(OFFER))
        .await;
    refused(&hidden, "not_live");
    let unknown = json!({"stream_id": "0000000000000000", "offer": OFFER});
    let unknown = phones.ask(PHONE, "mission.video.play", unknown).await;
    assert_eq!(hidden["reason"], unknown["reason"]);
    for offer in ["", " "] {
        let result = phones.ask(PHONE, "mission.video.play", play(offer)).await;
        refused(&result, "invalid_payload");
    }
    let result = phones.ask(PHONE, "mission.video.play", play("other")).await;
    refused(&result, "unplayable");
    phones.setup.media.lock().expect("media").broken = true;
    let result = phones.ask(PHONE, "mission.video.play", play(OFFER)).await;
    refused(&result, "video_unavailable");
    assert_eq!(sessions(), 1);

    let result = phones.ask(PHONE, "mission.video.dance", json!({})).await;
    refused(&result, "unknown_command");
    phones.setup.state.video.replace(None);
    let result = phones.ask(PHONE, "mission.video.list", json!({})).await;
    refused(&result, "video_off");
}
