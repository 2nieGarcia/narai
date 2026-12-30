//! The Unix socket. The folder around it, open to this user alone, is the guard.

use std::fs::{self, DirBuilder, Permissions};
use std::io;
use std::net::Shutdown;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{Handler, Listener, Shared};

pub type Stream = UnixStream;

/// Where the socket may be. The app listens on the first; a client tries each, since it may have
/// been started without XDG_RUNTIME_DIR.
pub fn addresses(identifier: &str, config_dir: &Path) -> io::Result<Vec<PathBuf>> {
    // Some clients start their servers without XDG_RUNTIME_DIR; this is where it points then.
    let usual = || {
        let user = fs::metadata(config_dir).ok()?.uid();
        Some(PathBuf::from(format!("/run/user/{user}"))).filter(|p| p.is_dir())
    };
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(usual)
        .map(|p| p.join(identifier).join("mcp.sock"));
    let fallback = config_dir.join("ipc").join("mcp.sock");
    Ok(runtime.into_iter().chain([fallback]).collect())
}

pub fn start(path: &Path, handler: Handler) -> io::Result<Listener> {
    if let Some(folder) = path.parent() {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
        fs::set_permissions(folder, Permissions::from_mode(0o700))?;
    }
    // A socket file nobody answers is left over from a crash.
    if path.exists() {
        if UnixStream::connect(path).is_ok() {
            return Err(io::ErrorKind::AddrInUse.into());
        }
        fs::remove_file(path)?;
    }
    let socket = UnixListener::bind(path)?;
    fs::set_permissions(path, Permissions::from_mode(0o600))?;
    let shared = Arc::new(Shared::default());
    let state = shared.clone();
    let accept = std::thread::spawn(move || {
        for stream in socket.incoming() {
            if !state.wait_for_room() {
                return;
            }
            if let Ok(stream) = stream {
                state.serve(stream, handler.clone());
            }
        }
    });
    Ok(Listener {
        shared,
        accept,
        address: path.to_path_buf(),
    })
}

pub fn connect(path: &Path) -> io::Result<UnixStream> {
    UnixStream::connect(path)
}

/// Get the accept thread out of accept, then remove the socket file.
pub(super) fn wake(path: &Path) {
    let _ = UnixStream::connect(path);
    let _ = fs::remove_file(path);
}

/// End a read or write that another thread is blocked in.
pub(super) fn cancel(stream: &UnixStream) {
    let _ = stream.shutdown(Shutdown::Both);
}
