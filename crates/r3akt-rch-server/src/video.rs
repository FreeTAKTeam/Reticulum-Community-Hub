//! Live video: which streams exist, who may publish them and which are live.
//! The shared `r3akt-video` crate controls `MediaMTX` and owns the rules; this
//! module adds what is RCH's own. See `docs/video-server.md`.
mod announce;
mod playback;
mod routes;
#[cfg(test)]
mod video_tests;
mod worker;

use std::sync::{Arc, RwLock};

use r3akt_video::mediamtx::{AddressError, MediaMtxClient, MediaMtxPlayer, publish_address};
use rand_core::{OsRng, RngCore as _};
use serde::Serialize;

use super::{ApiError, AppState, config_section_value};
pub(super) use announce::still_current;
pub(super) use playback::{openapi_play, openapi_stop, playback_routes};
pub(super) use routes::{media_routes, openapi_stream, openapi_streams, operator_routes};
pub use worker::spawn_video_worker;

pub(super) struct VideoService {
    client: MediaMtxClient,
    /// None when no WebRTC address is configured: then nothing can be watched.
    player: Option<Arc<MediaMtxPlayer>>,
    publish_address: Option<String>,
    /// Opens the media server for RCH itself. It lives as long as the process,
    /// because `MediaMTX` asks RCH to check it each time.
    hub_key: String,
    changed: tokio::sync::Notify,
    status: RwLock<ServerStatus>,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct ServerStatus {
    /// None until the first check.
    reachable: Option<bool>,
    checked_at: Option<u64>,
    error: Option<String>,
}

impl VideoService {
    fn from_settings(
        mut read: impl FnMut(&str) -> Result<Option<String>, ApiError>,
    ) -> Result<Option<Self>, ApiError> {
        let publish = read("publish_url")?;
        let webrtc = read("webrtc_url")?;
        let Some(api) = read("api_url")? else {
            if publish.is_some() || webrtc.is_some() {
                return Err(ApiError::Unprocessable(
                    "video publish_url and webrtc_url need video api_url".into(),
                ));
            }
            return Ok(None);
        };
        let refused = |error: AddressError| ApiError::Unprocessable(error.to_string());
        let hub_key = new_key();
        Ok(Some(Self {
            client: MediaMtxClient::new(&api, &hub_key).map_err(refused)?,
            player: webrtc
                .map(|address| MediaMtxPlayer::new(&address, &hub_key).map(Arc::new))
                .transpose()
                .map_err(refused)?,
            publish_address: publish
                .map(|address| publish_address(&address).map_err(refused))
                .transpose()?,
            hub_key,
            changed: tokio::sync::Notify::new(),
            status: RwLock::default(),
        }))
    }
}

impl AppState {
    /// Turns video on when `RCH_VIDEO_API_URL`, or `api_url` in the `[video]`
    /// section of the configuration, names a media server.
    pub fn configure_video(mut self) -> Result<Self, ApiError> {
        let path = self.config_path.clone();
        self.video = VideoService::from_settings(|name| {
            let variable = format!("RCH_VIDEO_{}", name.to_ascii_uppercase());
            let value = match std::env::var(&variable) {
                Ok(value) => Some(value),
                Err(std::env::VarError::NotPresent) => path
                    .as_deref()
                    .and_then(|path| config_section_value(path, "video", &[name])),
                Err(error) => {
                    return Err(ApiError::Unprocessable(format!("{variable}: {error}")));
                }
            };
            Ok(value
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty()))
        })?
        .map(Arc::new);
        Ok(self)
    }

    fn video(&self) -> Result<&Arc<VideoService>, ApiError> {
        self.video.as_ref().ok_or_else(|| {
            ApiError::ServiceUnavailable(
                "Video is off. Set RCH_VIDEO_API_URL to the MediaMTX API address.".into(),
            )
        })
    }
}

/// 128 random bits, as 32 hexadecimal digits.
fn new_key() -> String {
    let mut bytes = [0_u8; 16];
    OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn fixed_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    hex::decode_to_slice(text, &mut bytes).ok()?;
    Some(bytes)
}

fn unix_now() -> Result<u64, ApiError> {
    u64::try_from(super::unix_now_ms() / 1_000)
        .map_err(|error| ApiError::Internal(format!("system clock: {error}")))
}
