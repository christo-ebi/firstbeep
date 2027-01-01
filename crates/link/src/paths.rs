//! Where recordings, users and the socket are kept.

use std::path::{Path, PathBuf};

/// `~/.local/share/firstbeep/sessions`, unless the system says otherwise.
pub fn sessions() -> PathBuf {
    let home = || std::env::home_dir().unwrap_or_default().join(".local/share");
    from_variable("XDG_DATA_HOME").unwrap_or_else(home).join("firstbeep/sessions")
}

/// `~/.config/firstbeep/users.kdl`, unless the system says otherwise.
pub fn users() -> PathBuf {
    let home = || std::env::home_dir().unwrap_or_default().join(".config");
    from_variable("XDG_CONFIG_HOME").unwrap_or_else(home).join("firstbeep/users.kdl")
}

/// Holds the secret with which programs of the same user show the server on this
/// port who they are. It lies next to the socket of the recorder.
pub fn server_token(socket: &Path, port: u16) -> PathBuf {
    socket.with_file_name(format!("server-{port}.token"))
}

/// The socket of the recorder. The folder belongs to the user alone.
pub fn recorder_socket() -> PathBuf {
    let shared = || std::env::temp_dir().join(format!("firstbeep-{}", std::env::var("USER").unwrap_or_default()));
    from_variable("XDG_RUNTIME_DIR").map_or_else(shared, |own| own.join("firstbeep")).join("recorder.sock")
}

fn from_variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute())
}
