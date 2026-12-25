//! The addresses of the media server: where they come from, and how the
//! operator reads, tests and changes them while RCH runs.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Video, VideoService, explain, routes};
use crate::{
    ApiError, AppState, ConfigFileKind, backup_config_file, config_section_value,
    normalize_optional_text, read_config_file, setup_files, upsert_ini_setting, validate_ini_text,
};

const SECTION: &str = "video";

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[allow(clippy::struct_field_names, reason = "the names of the settings")]
pub(super) struct VideoSettings {
    pub api_url: Option<String>,
    pub webrtc_url: Option<String>,
    pub publish_url: Option<String>,
}

impl VideoSettings {
    /// Each value with its name in `config.ini` and in JSON.
    fn fields(&mut self) -> [(&'static str, &'static str, &mut Option<String>); 3] {
        [
            ("api_url", "apiUrl", &mut self.api_url),
            ("webrtc_url", "webrtcUrl", &mut self.webrtc_url),
            ("publish_url", "publishUrl", &mut self.publish_url),
        ]
    }
}

fn variable(name: &str) -> String {
    format!("RCH_VIDEO_{}", name.to_ascii_uppercase())
}

/// An environment variable wins over `[video]` in the configuration. Returns
/// the JSON names of the values that come from the environment, too.
fn read(path: Option<&Path>) -> Result<(VideoSettings, Vec<&'static str>), ApiError> {
    let mut settings = VideoSettings::default();
    let mut fixed = Vec::new();
    for (name, json_name, value) in settings.fields() {
        let variable = variable(name);
        *value = match std::env::var(&variable) {
            Ok(text) => {
                fixed.push(json_name);
                normalize_optional_text(Some(text))
            }
            Err(std::env::VarError::NotPresent) => {
                path.and_then(|path| config_section_value(path, SECTION, &[name]))
            }
            Err(error) => {
                return Err(ApiError::Unprocessable(format!("{variable}: {error}")));
            }
        };
    }
    Ok((settings, fixed))
}

impl AppState {
    /// Turns video on when `RCH_VIDEO_API_URL`, or `api_url` in the `[video]`
    /// section of the configuration, names a media server.
    pub fn configure_video(self) -> Result<Self, ApiError> {
        let (settings, _) = read(self.config_path.as_deref().map(PathBuf::as_path))?;
        let service = VideoService::new(&settings, &self.video.hub_key)?;
        self.video.replace(service);
        Ok(self)
    }
}

pub(crate) fn server_routes() -> Router<AppState> {
    Router::new()
        .route("/Video/Server", get(show).put(save))
        .route("/Video/Server/Test", post(test))
}

async fn show(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    blocking(move || answer(&state)).await
}

fn answer(state: &AppState) -> Result<Json<Value>, ApiError> {
    let (settings, fixed) = read(state.config_path.as_deref().map(PathBuf::as_path))?;
    Ok(Json(json!({
        "settings": settings,
        "fixed": fixed,
        "canSave": state.config_path.is_some(),
    })))
}

/// Saves the addresses and uses them from now on, without a restart.
async fn save(
    State(state): State<AppState>,
    Json(settings): Json<VideoSettings>,
) -> Result<Json<Value>, ApiError> {
    blocking(move || {
        let _guard = state
            .setup_lock
            .lock()
            .map_err(|error| ApiError::Internal(error.to_string()))?;
        let service = service(settings.clone(), &state.video)?;
        write(&state, settings)?;
        let previous = state.video.replace(Some(service));
        leave(&state, previous.as_deref());
        state.video.changed.notify_one();
        answer(&state)
    })
    .await
}

fn service(mut settings: VideoSettings, video: &Video) -> Result<VideoService, ApiError> {
    for (_, _, value) in settings.fields() {
        *value = normalize_optional_text(value.take());
    }
    VideoService::new(&settings, &video.hub_key)?
        .ok_or_else(|| ApiError::Unprocessable("The MediaMTX API address is needed".into()))
}

fn write(state: &AppState, mut settings: VideoSettings) -> Result<(), ApiError> {
    let path = state
        .config_path
        .as_deref()
        .ok_or_else(|| ApiError::BadRequest("Configuration path is not configured".into()))?;
    let (mut current, fixed) = read(Some(path))?;
    let before = read_config_file(Some(path))?;
    let mut body = before.clone();
    for ((name, json_name, value), (_, _, current)) in
        settings.fields().into_iter().zip(current.fields())
    {
        let value = normalize_optional_text(value.take());
        if value == *current {
            continue;
        }
        if fixed.contains(&json_name) {
            return Err(ApiError::Conflict(format!(
                "{} is set on the hub's machine. Change it there.",
                variable(name)
            )));
        }
        body = upsert_ini_setting(&body, SECTION, name, value.as_deref().unwrap_or_default())?;
    }
    if body == before {
        return Ok(());
    }
    let errors = validate_ini_text(&body);
    if !errors.is_empty() {
        return Err(ApiError::BadRequest(format!(
            "Invalid configuration: {}",
            errors.join("; ")
        )));
    }
    backup_config_file(path, ConfigFileKind::Hub)?;
    let mut files = setup_files::SetupFiles::default();
    files.stage(path, body)?;
    files.install()
}

/// Takes the hub's paths from a server that it no longer uses, so that no
/// device goes on sending to it. That server may be gone already.
fn leave(state: &AppState, previous: Option<&VideoService>) {
    let now = state.video.service();
    let Some(previous) =
        previous.filter(|previous| now.is_none_or(|now| now.api_url != previous.api_url))
    else {
        return;
    };
    if let Err(error) = previous.client.sync(&BTreeSet::new()) {
        eprintln!("video paths stay on the previous server: {error}");
    }
}

/// Tries the addresses without using them for a stream. Changes nothing.
async fn test(
    State(state): State<AppState>,
    Json(settings): Json<VideoSettings>,
) -> Result<Json<Value>, ApiError> {
    blocking(move || {
        let service = service(settings, &state.video)?;
        let (version, problems) = match service.client.setup() {
            Err(error) => (None, vec![explain(&error)]),
            Ok(setup) => {
                let problems = problems(&service, setup.rtmp, setup.webrtc, setup.access_address);
                (Some(setup.version), problems)
            }
        };
        Ok(Json(json!({"version": version, "problems": problems})))
    })
    .await
}

fn problems(
    service: &VideoService,
    rtmp: bool,
    webrtc: bool,
    access_address: Option<String>,
) -> Vec<String> {
    let mut problems = Vec::new();
    if !access_address.is_some_and(|address| address.ends_with(routes::ACCESS_PATH)) {
        problems.push(format!(
            "MediaMTX does not ask this hub who may send. Set its authMethod to http, and its authHTTPAddress to this hub's address followed by {}.",
            routes::ACCESS_PATH
        ));
    }
    if !rtmp {
        problems.push("RTMP is off in MediaMTX, so no device can send to it.".into());
    }
    if !webrtc {
        problems.push("WebRTC is off in MediaMTX, so nobody can watch.".into());
    } else if let Some(Err(error)) = service.player.as_ref().map(|player| player.check()) {
        problems.push(format!("Nobody can watch: {error}."));
    }
    problems
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| ApiError::Internal(error.to_string()))?
}

fn openapi_body() -> Value {
    json!({"required": true, "content": {"application/json": {"schema": {
        "type": "object",
        "additionalProperties": false,
        "required": ["apiUrl"],
        "properties": {
            "apiUrl": {"type": "string", "description": "MediaMTX API, for example http://127.0.0.1:9997"},
            "webrtcUrl": {"type": ["string", "null"], "description": "MediaMTX WebRTC server. Without it nobody can watch through this hub."},
            "publishUrl": {"type": ["string", "null"], "description": "RTMP address that the devices reach"}
        }
    }}}})
}

pub(crate) fn openapi_server() -> Value {
    json!({
        "get": {
            "summary": "The addresses of the video server.",
            "responses": {"200": {"description": "fixed names the addresses that environment variables set: those can't be changed here."}}
        },
        "put": {
            "summary": "Save the addresses of the video server and use them without a restart.",
            "requestBody": openapi_body(),
            "responses": {
                "200": {"description": "Saved and in use. The answer is the same as for GET."},
                "409": {"description": "An environment variable sets one of the changed addresses."},
                "422": {"description": "An address is missing or invalid."}
            }
        }
    })
}

pub(crate) fn openapi_server_test() -> Value {
    json!({
        "post": {
            "summary": "Try the addresses of a video server without saving them.",
            "requestBody": openapi_body(),
            "responses": {
                "200": {"description": "The version of MediaMTX, or null when it can't be used, and a list of problems in plain words."},
                "422": {"description": "An address is missing or invalid."}
            }
        }
    })
}
