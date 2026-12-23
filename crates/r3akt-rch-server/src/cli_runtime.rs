use r3akt_rch_server::{AppState, request_runtime_exit, shutdown_runtime_for_exit};
use tokio::task::JoinHandle;

// glibc's per-thread arenas kept hundreds of MiB of freed memory until it was swapped out (#391).
#[global_allocator]
static GLOBAL_ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

pub(super) fn cleanup_after_startup_failure(state: &AppState, phase: &str) {
    if let Err(error) = shutdown_runtime_for_exit(state) {
        eprintln!("runtime cleanup after {phase} failure: {error}");
    }
}

/// Drain the CLI's owned workers before releasing the SDK and managed daemon.
pub(super) async fn finish<const N: usize>(
    state: &AppState,
    workers: [(&str, JoinHandle<()>); N],
) -> Result<(), String> {
    // Also covers a serve failure without a shutdown signal. Each worker retains
    // its active blocking job until this join completes.
    request_runtime_exit(state);
    let mut errors = Vec::new();
    for (name, worker) in workers {
        if let Err(error) = worker.await {
            errors.push(format!("{name} worker join: {error}"));
        }
    }
    if let Err(error) = shutdown_runtime_for_exit(state) {
        errors.push(error);
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
