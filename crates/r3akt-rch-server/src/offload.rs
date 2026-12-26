//! Keeps `SQLite`, file and daemon calls off Tokio's async threads.
use super::{ApiError, IntoResponse, Next, Request, Response, State};
use axum::body::{Body, Bytes};
use axum::extract::FromRequest;
use std::sync::Arc;
use tokio::sync::Semaphore;

/// How many handlers of one route group may run at once. Reads have their own permits, so
/// writers queued behind a slow commit cannot hold them up.
#[derive(Clone)]
pub(super) struct Permits {
    reads: Arc<Semaphore>,
    writes: Arc<Semaphore>,
}

impl Permits {
    pub(super) fn new(reads: usize, writes: usize) -> Self {
        Self {
            reads: Arc::new(Semaphore::new(reads)),
            writes: Arc::new(Semaphore::new(writes)),
        }
    }
}

/// Runs the handler on a blocking thread, where it may call `SQLite` directly.
pub(super) async fn handler(
    State(permits): State<Permits>,
    request: Request,
    next: Next,
) -> Response {
    // Read the body first: a slow client must not occupy a permit and a thread.
    let (parts, body) = request.into_parts();
    let bytes = match Bytes::from_request(Request::from_parts(parts.clone(), body), &()).await {
        Ok(bytes) => bytes,
        Err(rejection) => return rejection.into_response(),
    };
    let request = Request::from_parts(parts, Body::from(bytes));
    let permits = if request.method().is_safe() {
        permits.reads
    } else {
        permits.writes
    };
    let permit = match permits.acquire_owned().await {
        Ok(permit) => permit,
        Err(error) => return ApiError::ServiceUnavailable(error.to_string()).into_response(),
    };
    let runtime = tokio::runtime::Handle::current();
    blocking(move || {
        let _permit = permit;
        runtime.block_on(next.run(request))
    })
    .await
    .unwrap_or_else(IntoResponse::into_response)
}

/// Runs one call on a blocking thread.
pub(super) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| ApiError::Internal(error.to_string()))
}
