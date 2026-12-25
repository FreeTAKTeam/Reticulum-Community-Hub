//! A phone that starts a video of its own, from the right it needs to its end.
use super::phone::Phones;
use super::*;

const MEMBER: &str = "member-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

impl Phones {
    async fn right(&self, method: Method, subject_type: &str, subject_id: &str) {
        let body = json!({
            "subject_type": subject_type, "subject_id": subject_id,
            "operation": "mission.video.publish",
        });
        let call = self
            .setup
            .call(method, "/api/r3akt/rights/grants", Some(body));
        assert_eq!(call.await.0, StatusCode::OK);
    }

    async fn publish(&self, phone: &str, args: Value) -> Value {
        let mut all = json!({"name": "Ana", "team_uid": TEAM});
        let more = args.as_object().expect("args").clone();
        all.as_object_mut().expect("args").extend(more);
        self.ask(phone, "mission.video.publish", all).await
    }

    async fn listed(&self) -> Vec<Value> {
        let (_, list) = self.setup.call(Method::GET, "/Video/Streams", None).await;
        list["items"].as_array().expect("items").clone()
    }

    fn change(&self, sql: &str) {
        let path = self.setup.state.sqlite_path.as_deref().expect("path");
        let connection = rusqlite::Connection::open(path).expect("database");
        connection.execute(sql, []).expect("change");
    }
}

fn refused(result: &Value, code: &str) {
    assert_eq!(result["status"], "rejected", "{result}");
    assert_eq!(result["reason_code"], code, "{result}");
}

/// The stream's ID, its path and its key.
fn address(result: &Value) -> (String, String, String) {
    let id = result["result"]["stream_id"].as_str().expect("id");
    let url = result["result"]["url"].as_str().expect("url");
    let (path, key) = url
        .strip_prefix("rtmp://video.example.org:1935/")
        .and_then(|rest| rest.split_once("?user=rch&pass="))
        .expect("address");
    (id.to_owned(), path.to_owned(), key.to_owned())
}

#[tokio::test(flavor = "multi_thread")]
async fn only_someone_with_the_right_may_send() {
    let phones = Phones::new().await;
    refused(&phones.publish(PHONE, json!({})).await, "unauthorized");
    // The right belongs to one person, not to the team.
    phones.right(Method::PUT, "team_member", MEMBER).await;
    let mate = phones.publish(OFFLINE_PHONE, json!({})).await;
    refused(&mate, "unauthorized");
    let (id, path, key) = address(&phones.publish(PHONE, json!({"device": "binox"})).await);
    phones.setup.pass().await;
    let access = |key: String| {
        let (phones, path) = (&phones, &path);
        async move { phones.setup.access("publish", path, &key).await }
    };
    assert_eq!(access(key.clone()).await, StatusCode::NO_CONTENT);
    assert_eq!(access("other".into()).await, StatusCode::FORBIDDEN);

    // The operator sees whose it is, and never its key.
    let listed = phones.listed().await;
    let of = |name: &str| listed[0][name].clone();
    assert_eq!(
        [of("name"), of("device"), of("operatorUid"), of("fromPhone")],
        [json!("Ana"), json!("binox"), json!(MEMBER), json!(true)]
    );
    assert!(!json!(listed).to_string().contains(&key));

    // The team hears of it, and can watch.
    phones.live(&id).await;
    let list = phones
        .ask(OFFLINE_PHONE, "mission.video.list", json!({}))
        .await;
    assert_eq!(list["result"]["items"][0]["stream_id"], id);

    // Without the right it ends by itself.
    phones.right(Method::DELETE, "team_member", MEMBER).await;
    phones.setup.pass().await;
    assert!(phones.listed().await.is_empty());
    assert_eq!(access(key).await, StatusCode::FORBIDDEN);
    let paths = phones.setup.media.lock().expect("media").configured.clone();
    assert!(!paths.contains_key(&path));
    assert_eq!(
        phones.setup.events(),
        [
            "video_server_ready",
            "video_stream_started",
            "video_right_withdrawn",
            "video_stream_ended"
        ]
    );
    refused(&phones.publish(PHONE, json!({})).await, "unauthorized");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_denial_wins_and_a_wrong_request_adds_nothing() {
    let phones = Phones::new().await;
    phones.right(Method::PUT, "identity", PHONE).await;
    let ask = |args| phones.publish(PHONE, args);
    let other_team = r3akt_profile_rch::teams::CANONICAL_TEAMS[1].0;
    refused(&ask(json!({"team_uid": other_team})).await, "not_in_team");
    refused(&ask(json!({"team_uid": null})).await, "not_in_team");
    for wrong in [
        json!({"name": ""}),
        json!({"name": "a name of more than 24 bytes"}),
        json!({"device": "toaster"}),
        json!({"object_id": "12"}),
    ] {
        refused(&ask(wrong).await, "invalid_payload");
    }
    assert!(phones.listed().await.is_empty());
    address(&ask(json!({})).await);
    phones.right(Method::DELETE, "team_member", MEMBER).await;
    refused(&ask(json!({})).await, "unauthorized");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_has_one_stream_for_each_device() {
    let phones = Phones::new().await;
    phones.right(Method::PUT, "team_member", MEMBER).await;
    let first = address(&phones.publish(PHONE, json!({})).await);
    phones.live(&first.0).await;
    // Its first answer may be lost, so a live stream is given again.
    let again = address(&phones.publish(PHONE, json!({"name": "New"})).await);
    assert_eq!(first, again);
    let binox = address(&phones.publish(PHONE, json!({"device": "binox"})).await);
    let newer = address(&phones.publish(PHONE, json!({"device": "binox"})).await);
    assert_ne!(binox, newer);
    assert_eq!(phones.listed().await.len(), 2);

    // Nobody ends the stream of someone else.
    let end =
        |phone, id: &str| phones.ask(phone, "mission.video.unpublish", json!({"stream_id": id}));
    refused(&end(OFFLINE_PHONE, &first.0).await, "not_found");
    let operators = phones.stream("Drone 1", TEAM).await;
    refused(&end(PHONE, &operators).await, "not_found");

    // What an operator stopped, the phone can't start anew.
    let stop = format!("/Video/Streams/{}/Stop", first.0);
    phones.setup.call(Method::POST, &stop, None).await;
    refused(&phones.publish(PHONE, json!({})).await, "stopped");
    refused(&end(PHONE, &first.0).await, "not_found");
    let start = format!("/Video/Streams/{}/Start", first.0);
    phones.setup.call(Method::POST, &start, None).await;

    assert_eq!(end(PHONE, &first.0).await["result"]["status"], "ok");
    let left = phones.listed().await;
    assert!(left.iter().all(|stream| stream["streamId"] != first.0));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unused_stream_leaves_and_a_used_one_stays() {
    let phones = Phones::new().await;
    phones.right(Method::PUT, "team_member", MEMBER).await;
    let (used, ..) = address(&phones.publish(PHONE, json!({})).await);
    let (stopped, ..) = address(&phones.publish(PHONE, json!({"device": "drone"})).await);
    address(&phones.publish(PHONE, json!({"device": "binox"})).await);
    let operators = phones.stream("Drone 1", TEAM).await;
    phones.live(&used).await;
    let stop = format!("/Video/Streams/{stopped}/Stop");
    phones.setup.call(Method::POST, &stop, None).await;
    phones.setup.pass().await;
    assert_eq!(phones.listed().await.len(), 4, "its ten minutes still run");
    phones.change("UPDATE rch_video_streams SET keep_until=1 WHERE phone IS NOT NULL");
    for _ in 0..2 {
        phones.setup.pass().await;
        let left: BTreeSet<String> = phones
            .listed()
            .await
            .iter()
            .map(|stream| stream["streamId"].as_str().expect("id").to_owned())
            .collect();
        let expected = [&used, &stopped, &operators].map(Clone::clone);
        assert_eq!(left, BTreeSet::from(expected));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn phones_can_not_fill_the_hub() {
    let phones = Phones::new().await;
    phones.right(Method::PUT, "team_member", MEMBER).await;
    for number in 0..9 {
        phones.stream(&format!("Of a phone {number}"), TEAM).await;
    }
    phones.change(&format!(
        "UPDATE rch_video_streams SET phone='{OFFLINE_PHONE}',keep_until=9999999999"
    ));
    refused(&phones.publish(PHONE, json!({})).await, "full");
    // An operator still can add one.
    phones.stream("Drone 1", TEAM).await;
    phones.change("DELETE FROM rch_video_streams WHERE name='Of a phone 0'");
    address(&phones.publish(PHONE, json!({})).await);
}
