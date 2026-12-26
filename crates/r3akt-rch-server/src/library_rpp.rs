//! Mission Library RPP sidecar (RCH #355). RCH's LXMF traffic goes through
//! reticulumd; RPP needs Links and Resources, so this optional sidecar runs
//! its own RNS transport, connected over TCP to the node named by
//! `RCH_RPP_TCP` (`host:port`), with a persisted identity next to the
//! database. It serves Packages that `mission.library.item.fetch` prepared,
//! only to the identities it granted.
use super::{AppState, RchSqliteStore};
use r3akt_rch_core::{LibraryRppPackage, RchCoreError};
use rns_transport::identity::PrivateIdentity;
use rns_transport::iface::tcp_client::TcpClient;
use rns_transport::transport::{Transport, TransportConfig};
use rpp_core::rns::system_clock;
use rpp_core::rns_share::{ShareNode, SharedPackage};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const IDENTITY_FILE: &str = "rch_rpp_identity";
/// Holds copies of attachments kept in the database (`rch-db:N`), because
/// RPP builds and serves Packages from files.
const BLOB_DIR: &str = "rch_rpp_files";

pub(crate) struct LibraryRpp {
    pub(crate) node: Arc<ShareNode>,
    handle: tokio::runtime::Handle,
    served: Mutex<HashSet<[u8; 16]>>,
    blob_dir: PathBuf,
}

// shortcut: one sidecar per process (RCH runs one hub per process); move it
// into AppState if several hubs ever share a process.
static LIBRARY_RPP: OnceLock<LibraryRpp> = OnceLock::new();

pub(crate) fn library_rpp() -> Option<&'static LibraryRpp> {
    LIBRARY_RPP.get()
}

pub(crate) fn shared_package(
    token: &[u8],
    manifest: Vec<u8>,
    publication: Vec<u8>,
) -> Option<SharedPackage> {
    Some(SharedPackage {
        package_token: token.try_into().ok()?,
        manifest,
        publication,
    })
}

impl LibraryRpp {
    /// The file an attachment is packaged from: its own path, or for bytes
    /// kept in the database, the copy under `blob_dir`.
    pub(crate) fn source_path(&self, file_id: u64, record_path: &str) -> PathBuf {
        if record_path.starts_with("rch-db:") {
            self.blob_dir.join(file_id.to_string())
        } else {
            PathBuf::from(record_path)
        }
    }

    /// Writes a database-kept attachment to `path` once (attachments are
    /// immutable per file id), via a temporary file so a crash leaves no
    /// partial copy behind.
    pub(crate) fn write_blob(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        if path.exists() {
            return Ok(());
        }
        std::fs::create_dir_all(&self.blob_dir)?;
        let partial = path.with_extension("partial");
        std::fs::write(&partial, bytes)?;
        std::fs::rename(&partial, path)
    }

    /// Makes a prepared Package reachable once; later calls only grant.
    pub(crate) fn serve(&'static self, shared: SharedPackage, path: PathBuf, recipient: [u8; 16]) {
        self.node.allow(&shared, recipient);
        let destination = self.node.package_destination(&shared);
        let first = self
            .served
            .lock()
            .map(|mut set| set.insert(destination))
            .unwrap_or(false);
        if first {
            self.handle.spawn(async move {
                if let Err(error) = self.node.serve(&shared, path, [recipient]).await {
                    eprintln!("library rpp: serving package failed: {error}");
                }
            });
        }
    }
}

fn load_identity(path: &Path) -> std::io::Result<PrivateIdentity> {
    if let Ok(bytes) = std::fs::read(path) {
        return PrivateIdentity::from_private_key_bytes(&bytes)
            .map_err(|error| std::io::Error::other(format!("{error:?}")));
    }
    let identity = PrivateIdentity::new_from_rand(rand_core::OsRng);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    std::io::Write::write_all(&mut options.open(path)?, &identity.to_private_key_bytes())?;
    Ok(identity)
}

/// Every published package, with the stored path of its file while that still exists.
fn packages_with_files(
    database: &Path,
) -> Result<Vec<(LibraryRppPackage, Option<String>)>, RchCoreError> {
    let store = RchSqliteStore::open_read_only(database)?;
    store
        .library_rpp_packages()?
        .into_iter()
        .map(|package| {
            let file = match store.load_file_attachment(package.file_id, "file")? {
                None => store.load_file_attachment(package.file_id, "image")?,
                file => file,
            };
            Ok((package, file.map(|record| record.path)))
        })
        .collect()
}

/// Starts the sidecar when `RCH_RPP_TCP` is set and the hub has a database.
pub(crate) fn spawn_library_rpp(state: AppState) -> Option<tokio::task::JoinHandle<()>> {
    let endpoint = std::env::var("RCH_RPP_TCP")
        .ok()
        .filter(|value| !value.trim().is_empty())?;
    let database = state.sqlite_path.as_deref().map(PathBuf::from)?;
    Some(tokio::spawn(async move {
        let identity_path = database
            .parent()
            .unwrap_or(Path::new("."))
            .join(IDENTITY_FILE);
        let identity = match load_identity(&identity_path) {
            Ok(identity) => identity,
            Err(error) => {
                eprintln!("library rpp: identity {}: {error}", identity_path.display());
                return;
            }
        };
        let transport = Arc::new(Transport::new(TransportConfig::new(
            "rch-library",
            &identity,
            false,
        )));
        transport.iface_manager().lock().await.spawn(
            TcpClient::new(endpoint.trim().to_string()),
            TcpClient::spawn,
        );
        let node = ShareNode::start(transport, identity, system_clock, |_| {}).await;
        let blob_dir = identity_path.with_file_name(BLOB_DIR);
        let rpp = LIBRARY_RPP.get_or_init(|| LibraryRpp {
            node,
            handle: tokio::runtime::Handle::current(),
            served: Mutex::default(),
            blob_dir,
        });
        // Grants are per fetch; a REM fetching again after restart is re-granted.
        let packages = match crate::offload::blocking(move || packages_with_files(&database)).await
        {
            Ok(Ok(packages)) => packages,
            Ok(Err(error)) => {
                eprintln!("library rpp: packages not republished: {error}");
                Vec::new()
            }
            Err(error) => {
                eprintln!("library rpp: packages not republished: {error}");
                Vec::new()
            }
        };
        for (package, file) in packages {
            let Some(shared) = shared_package(
                &package.package_token,
                package.manifest,
                package.publication,
            ) else {
                continue;
            };
            let path = file.map(|file| rpp.source_path(package.file_id, &file));
            if let Some(path) = path
                && rpp
                    .served
                    .lock()
                    .map(|mut set| set.insert(rpp.node.package_destination(&shared)))
                    .unwrap_or(false)
                && let Err(error) = rpp.node.serve(&shared, path, []).await
            {
                eprintln!(
                    "library rpp: republishing file {} failed: {error}",
                    package.file_id
                );
            }
        }
        eprintln!(
            "library rpp: serving as {}",
            hex::encode(rpp.node.me().hash())
        );
    }))
}

/// Installs a sidecar on an offline transport, for command tests.
#[cfg(test)]
pub(crate) async fn install_for_tests() -> &'static LibraryRpp {
    let identity = PrivateIdentity::new_from_rand(rand_core::OsRng);
    let transport = Arc::new(Transport::new(TransportConfig::new(
        "rch-library-test",
        &identity,
        false,
    )));
    let node = ShareNode::start(transport, identity, system_clock, |_| {}).await;
    LIBRARY_RPP.get_or_init(|| LibraryRpp {
        node,
        handle: tokio::runtime::Handle::current(),
        served: Mutex::default(),
        blob_dir: std::env::temp_dir().join(format!("{BLOB_DIR}-{}", uuid::Uuid::new_v4())),
    })
}
