//! Live video: which streams exist, who may publish them and which are live.
//! The shared `r3akt-video` crate controls `MediaMTX` and owns the rules; this
//! module adds what is RCH's own. See `docs/video-server.md`.
mod announce;
mod phone;
mod playback;
mod routes;
mod settings;
#[cfg(test)]
mod video_tests;
mod worker;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use r3akt_video::mediamtx::{
    AddressError, MediaMtxClient, MediaMtxError, MediaMtxPlayer, publish_address,
};
use rand_core::{OsRng, RngCore as _};
use serde::Serialize;

use super::{ApiError, AppState};
pub(super) use announce::{still_current, team};
pub(super) use phone::{Asked, PhoneRequest};
pub(super) use playback::{openapi_play, openapi_stop, playback_routes};
pub(super) use routes::{
    media_routes, openapi_start_stream, openapi_stop_stream, openapi_stream, openapi_streams,
    operator_routes,
};
use settings::VideoSettings;
pub(super) use settings::{openapi_server, openapi_server_test, server_routes};
pub use worker::spawn_video_worker;

/// What outlives a change of the settings.
pub(super) struct Video {
    /// Opens the media server for RCH itself. It lives as long as the process,
    /// because `MediaMTX` asks RCH to check it each time.
    hub_key: String,
    changed: tokio::sync::Notify,
    /// None while no media server is configured.
    service: RwLock<Option<Arc<VideoService>>>,
    phones: phone::PhoneQueue,
}

impl Default for Video {
    fn default() -> Self {
        Self {
            hub_key: new_key(),
            changed: tokio::sync::Notify::new(),
            service: RwLock::default(),
            phones: phone::PhoneQueue::default(),
        }
    }
}

impl Video {
    fn service(&self) -> Option<Arc<VideoService>> {
        self.service
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Returns the service that was used until now.
    fn replace(&self, service: Option<VideoService>) -> Option<Arc<VideoService>> {
        let mut current = self.service.write().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *current, service.map(Arc::new))
    }
}

pub(super) struct VideoService {
    api_url: String,
    client: MediaMtxClient,
    /// None when no WebRTC address is configured: then nothing can be watched.
    player: Option<Arc<MediaMtxPlayer>>,
    publish_address: Option<String>,
    status: RwLock<ServerStatus>,
    /// What the media server said about each live stream at the last look.
    seen: Mutex<BTreeMap<[u8; 8], worker::Seen>>,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct ServerStatus {
    /// None until the first check.
    reachable: Option<bool>,
    checked_at: Option<u64>,
    error: Option<String>,
    version: Option<String>,
}

impl VideoService {
    /// None when the settings name no media server.
    fn new(settings: &VideoSettings, hub_key: &str) -> Result<Option<Self>, ApiError> {
        let Some(api_url) = settings.api_url.clone() else {
            if settings.publish_url.is_some() || settings.webrtc_url.is_some() {
                return Err(ApiError::Unprocessable(
                    "video publish_url and webrtc_url need video api_url".into(),
                ));
            }
            return Ok(None);
        };
        let refused = |error: AddressError| ApiError::Unprocessable(error.to_string());
        Ok(Some(Self {
            client: MediaMtxClient::new(&api_url, hub_key).map_err(refused)?,
            api_url,
            player: settings
                .webrtc_url
                .as_deref()
                .map(|address| MediaMtxPlayer::new(address, hub_key).map(Arc::new))
                .transpose()
                .map_err(refused)?,
            publish_address: settings
                .publish_url
                .as_deref()
                .map(|address| publish_address(address).map_err(refused))
                .transpose()?,
            status: RwLock::default(),
            seen: Mutex::default(),
        }))
    }

    fn status(&self) -> ServerStatus {
        self.status
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// An error of the media server, in words that say what to look at.
fn explain(error: &MediaMtxError) -> String {
    match error {
        MediaMtxError::Connection { source, .. } => {
            format!("MediaMTX does not answer ({source}).")
        }
        MediaMtxError::Refused {
            status: 401 | 403, ..
        } => format!(
            "MediaMTX refuses this hub. Its authHTTPAddress must lead to this hub's {}.",
            routes::ACCESS_PATH
        ),
        _ => format!("This is not the API of a working MediaMTX ({error})."),
    }
}

impl AppState {
    fn video(&self) -> Result<Arc<VideoService>, ApiError> {
        self.video.service().ok_or_else(|| {
            ApiError::ServiceUnavailable(
                "Video is off. Set the address of the MediaMTX API first.".into(),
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
