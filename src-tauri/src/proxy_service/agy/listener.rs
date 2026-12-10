use std::{fs, path::Path};

use tokio::net::TcpListener;

const PORT_FILE: &str = "agy-local-port";

pub(super) fn saved_port(data_dir: &Path) -> Option<u16> {
    fs::read_to_string(data_dir.join(PORT_FILE))
        .ok()?
        .trim()
        .parse()
        .ok()
}

pub(in crate::proxy_service) async fn bind(data_dir: &Path) -> Result<TcpListener, String> {
    let saved = saved_port(data_dir).unwrap_or(0);
    let listener = match TcpListener::bind(("127.0.0.1", saved)).await {
        Ok(listener) => listener,
        Err(error) if saved != 0 && error.kind() == std::io::ErrorKind::AddrInUse => {
            TcpListener::bind(("127.0.0.1", 0))
                .await
                .map_err(|error| error.to_string())?
        }
        Err(error) => return Err(error.to_string()),
    };
    let port = listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    if port != saved {
        super::super::write_private_named_file_atomically(
            &data_dir.join(PORT_FILE),
            port.to_string().as_bytes(),
            "Antigravity bridge port",
        )?;
    }
    Ok(listener)
}
