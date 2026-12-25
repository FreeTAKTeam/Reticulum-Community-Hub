//! What the operator controls while RCH runs: stop and start a stream, see
//! what goes on, and change the server.
use super::*;

fn config() -> Value {
    json!({
        "rtmp": true, "webrtc": true, "authMethod": "http",
        "authHTTPAddress": "http://127.0.0.1:8000/internal/video/access",
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_stream_is_closed_until_it_is_started_again() {
    let setup = Setup::new().await;
    let (_, stream) = setup
        .call(Method::POST, "/Video/Streams", new_stream())
        .await;
    let id = stream["streamId"].as_str().expect("id");
    let path = stream["publish"]["path"].as_str().expect("path");
    let key = stream["publish"]["key"].as_str().expect("key");
    setup.media.lock().expect("media").live.insert(path.into());
    setup.pass().await;
    assert_eq!(
        setup.access("publish", path, key).await,
        StatusCode::NO_CONTENT
    );

    let stop = format!("/Video/Streams/{id}/Stop");
    for _ in 0..2 {
        let (status, _) = setup.call(Method::POST, &stop, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "also when it is stopped");
    }
    let (_, list) = setup.call(Method::GET, "/Video/Streams", None).await;
    assert_eq!(list["items"][0]["stopped"], true);
    assert_eq!(list["items"][0]["live"], false, "without a wait");
    assert_eq!(
        setup.access("publish", path, key).await,
        StatusCode::FORBIDDEN
    );
    // Two phones hear of the start, and once of the end.
    assert_eq!(setup.queued().len(), 4);

    // The path goes, and with it the connection of the device.
    setup.pass().await;
    assert!(setup.media.lock().expect("media").configured.is_empty());
    assert!(setup.media.lock().expect("media").live.is_empty());

    let start = format!("/Video/Streams/{id}/Start");
    let (status, _) = setup.call(Method::POST, &start, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        setup.access("publish", path, key).await,
        StatusCode::NO_CONTENT
    );
    setup.pass().await;
    let (_, list) = setup.call(Method::GET, "/Video/Streams", None).await;
    assert_eq!(list["items"][0]["stopped"], false);
    assert_eq!(list["items"][0]["live"], false, "the device sends, not RCH");
    setup.media.lock().expect("media").live.insert(path.into());
    setup.pass().await;
    let (_, list) = setup.call(Method::GET, "/Video/Streams", None).await;
    assert_eq!(list["items"][0]["live"], true);
    assert_eq!(list["items"][0]["revision"], 3);

    for action in ["Stop", "Start"] {
        let uri = format!("/Video/Streams/0000000000000000/{action}");
        let (status, _) = setup.call(Method::POST, &uri, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_live_stream_shows_what_the_server_knows() {
    let setup = Setup::new().await;
    let mut paths = Vec::new();
    for _ in 0..2 {
        let (_, stream) = setup
            .call(Method::POST, "/Video/Streams", new_stream())
            .await;
        paths.push(stream["publish"]["path"].as_str().expect("path").to_owned());
    }
    {
        let mut media = setup.media.lock().expect("media");
        media.live.insert(paths[0].clone());
        media.facts = json!({
            "readerCount": 2, "inboundBytes": 1000, "recording": true,
            "tracks2": [{"codec": "H264", "codecProps": {"width": 1280, "height": 720}}],
        });
    }
    setup.pass().await;
    let (_, list) = setup.call(Method::GET, "/Video/Streams", None).await;
    assert_eq!(list["server"]["version"], "v1.23.0");
    assert_eq!(list["maxStreams"], 32);
    let items = list["items"].as_array().expect("items");
    let live = items.iter().find(|item| item["live"] == true);
    assert_eq!(
        live.expect("live")["media"],
        json!({
            "viewers": 2, "bitrate": null, "codec": "H264",
            "width": 1280, "height": 720, "recording": true,
        })
    );
    let idle = items.iter().find(|item| item["live"] == false);
    assert_eq!(idle.expect("idle")["media"], Value::Null);

    // Old figures would look like current ones.
    setup.media.lock().expect("media").broken = true;
    setup.pass().await;
    let (_, list) = setup.call(Method::GET, "/Video/Streams", None).await;
    let items = list["items"].as_array().expect("items");
    assert!(items.iter().all(|item| item["media"].is_null()));
}

#[tokio::test(flavor = "multi_thread")]
async fn new_addresses_work_without_a_restart() {
    let setup = Setup::new().await;
    let config_path = setup.directory.join("config.ini");
    std::fs::write(&config_path, "# mine\n[hub]\nname = Base\n").expect("config");
    setup
        .call(Method::POST, "/Video/Streams", new_stream())
        .await;
    setup.pass().await;
    assert_eq!(setup.media.lock().expect("media").configured.len(), 1);

    let (address, other) = media_server().await;
    let body = json!({"apiUrl": address, "webrtcUrl": " ", "publishUrl": null});
    let (status, saved) = setup
        .call(Method::PUT, "/Video/Server", Some(body.clone()))
        .await;
    assert_eq!(status, StatusCode::OK);
    let expected = json!({
        "settings": {"apiUrl": address, "webrtcUrl": null, "publishUrl": null},
        "fixed": [], "canSave": true,
    });
    assert_eq!(saved, expected);
    let (_, shown) = setup.call(Method::GET, "/Video/Server", None).await;
    assert_eq!(shown, expected);
    let text = std::fs::read_to_string(&config_path).expect("config");
    assert!(text.starts_with("# mine\n[hub]\nname = Base\n"), "{text}");
    assert!(
        text.contains(&format!("[video]\napi_url = {address}\n")),
        "{text}"
    );

    assert!(
        setup.media.lock().expect("media").configured.is_empty(),
        "the previous server takes no more video for this hub"
    );
    setup.pass().await;
    assert_eq!(other.lock().expect("media").configured.len(), 1);
    let (_, list) = setup.call(Method::GET, "/Video/Streams", None).await;
    assert_eq!(list["playback"], false);

    // A bad address changes nothing.
    for bad in [
        json!({"apiUrl": "http://192.0.2.1:9997"}),
        json!({"apiUrl": ""}),
    ] {
        let (status, _) = setup.call(Method::PUT, "/Video/Server", Some(bad)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let (_, shown) = setup.call(Method::GET, "/Video/Server", None).await;
    assert_eq!(shown, expected);
    // The same addresses again need no new file.
    let files = || std::fs::read_dir(&setup.directory).expect("files").count();
    let before = files();
    setup.call(Method::PUT, "/Video/Server", Some(body)).await;
    assert_eq!(files(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_test_says_what_is_wrong_and_changes_nothing() {
    let setup = Setup::new().await;
    let (address, media) = media_server().await;
    let body = json!({"apiUrl": address, "webrtcUrl": address});
    let test = async |config: Value| {
        media.lock().expect("media").config = config;
        let (status, answer) = setup
            .call(Method::POST, "/Video/Server/Test", Some(body.clone()))
            .await;
        assert_eq!(status, StatusCode::OK);
        answer
    };
    assert_eq!(
        test(config()).await,
        json!({"version": "v1.23.0", "problems": []})
    );
    for (name, value, problem) in [
        ("rtmp", json!(false), "RTMP is off"),
        ("webrtc", json!(false), "WebRTC is off"),
        ("authMethod", json!("internal"), "does not ask this hub"),
        (
            "authHTTPAddress",
            json!("http://127.0.0.1/other"),
            "does not ask this hub",
        ),
    ] {
        let mut wrong = config();
        wrong[name] = value;
        let answer = test(wrong).await;
        let problems = answer["problems"].as_array().expect("problems");
        assert_eq!(problems.len(), 1, "{answer}");
        assert!(
            problems[0].as_str().expect("text").contains(problem),
            "{answer}"
        );
    }

    // Nothing listens on port 1.
    let nobody = json!({"apiUrl": "http://127.0.0.1:1"});
    let (_, answer) = setup
        .call(Method::POST, "/Video/Server/Test", Some(nobody))
        .await;
    assert_eq!(answer["version"], Value::Null);
    let problem = answer["problems"][0].as_str().expect("text");
    assert!(problem.starts_with("MediaMTX does not answer"), "{problem}");
    let (_, shown) = setup.call(Method::GET, "/Video/Server", None).await;
    assert_eq!(shown["settings"]["apiUrl"], Value::Null, "nothing saved");
}

/// `MediaMTX` asks RCH before it answers, also while video is still off.
#[tokio::test]
async fn a_first_server_can_be_tested_while_video_is_off() {
    let state = AppState::default().with_api_key(KEY);
    let body = json!({"action": "api", "path": "", "password": state.video.hub_key});
    let ask = async |body: Value| {
        call(
            &state,
            Method::POST,
            "/internal/video/access",
            Some(body),
            None,
        )
        .await
        .0
    };
    assert_eq!(ask(body.clone()).await, StatusCode::NO_CONTENT);
    let mut wrong = body;
    wrong["password"] = json!("x");
    assert_eq!(ask(wrong).await, StatusCode::FORBIDDEN);
    // Without a configuration file there is nowhere to save.
    let save = json!({"apiUrl": "http://127.0.0.1:9997"});
    let (status, _) = call(&state, Method::PUT, "/Video/Server", Some(save), Some(KEY)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
