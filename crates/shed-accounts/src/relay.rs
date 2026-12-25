use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use tokio::net::{TcpListener, TcpStream, UnixStream};
use tokio::task::JoinHandle;

use crate::keys::random_hex;

/// The relay: its loopback port and the forward's socket path it relays to.
pub struct Relay {
    addr: SocketAddr,
    dir: PathBuf,
    socket: Arc<Mutex<PathBuf>>,
}

async fn pass(mut tcp: TcpStream, socket: PathBuf) -> io::Result<()> {
    let mut up = UnixStream::connect(socket).await?;
    tokio::io::copy_bidirectional(&mut tcp, &mut up).await?;
    Ok(())
}

async fn accept(listener: TcpListener, to: impl Fn() -> PathBuf) {
    while let Ok((tcp, _)) = listener.accept().await {
        tokio::spawn(pass(tcp, to()));
    }
}

/// A loopback port that reaches one Unix socket, until it is dropped.
pub struct Front {
    port: u16,
    task: JoinHandle<()>,
}

impl Front {
    pub async fn to(socket: &Path) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let socket = socket.to_owned();
        let task = tokio::spawn(accept(listener, move || socket.clone()));
        Ok(Self { port, task })
    }

    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Front {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Relay {
    pub async fn start(state: &Path, dir: &Path) -> io::Result<Self> {
        let kept = state.with_file_name("relay-port");
        let port = std::fs::read_to_string(&kept)
            .ok()
            .and_then(|p| p.trim().parse().ok());
        let loopback = |port| SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let listener = match TcpListener::bind(loopback(port.unwrap_or(0))).await {
            Ok(listener) => listener,
            Err(_) => TcpListener::bind(loopback(0)).await?,
        };
        let addr = listener.local_addr()?;
        std::fs::write(&kept, addr.port().to_string())?;
        let socket = Arc::new(Mutex::new(PathBuf::new()));
        let current = Arc::clone(&socket);
        tokio::spawn(accept(listener, move || {
            let current = current.lock().unwrap_or_else(PoisonError::into_inner);
            current.clone()
        }));
        Ok(Self {
            addr,
            dir: dir.to_owned(),
            socket,
        })
    }

    /// The address it listens on.
    #[must_use]
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn next(&self) -> Result<PathBuf, shed_proto::RpcError> {
        let path = self.dir.join(format!("up-{}.sock", random_hex(4)?));
        let prev = {
            let mut socket = self.socket.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::replace(&mut *socket, path.clone())
        };
        if !prev.as_os_str().is_empty() {
            std::fs::remove_file(prev).ok();
        }
        Ok(path)
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        let current = self.socket.lock().unwrap_or_else(PoisonError::into_inner);
        if !current.as_os_str().is_empty() {
            std::fs::remove_file(&*current).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::{TcpStream, UnixListener};

    use super::Relay;
    use crate::store::tests::temp;

    #[tokio::test]
    async fn it_binds_loopback_on_its_kept_port_and_passes_bytes_to_the_newest_forward() {
        let dir = temp("relay");
        let state = dir.path().join("state.json");
        let relay = Relay::start(&state, dir.path()).await.expect("started");
        assert!(relay.addr().ip().is_loopback(), "{}", relay.addr());
        let kept = std::fs::read_to_string(dir.path().join("relay-port")).expect("kept");
        assert_eq!(kept, relay.addr().port().to_string());
        let forward = UnixListener::bind(relay.next().expect("a path")).expect("bound");
        let mut tcp = TcpStream::connect(relay.addr()).await.expect("connected");
        tcp.write_all(b"ping").await.expect("sent");
        let (mut up, _) = forward.accept().await.expect("relayed");
        let mut got = [0; 4];
        up.read_exact(&mut got).await.expect("read");
        assert_eq!(&got, b"ping");
        up.write_all(b"pong").await.expect("answered");
        tcp.read_exact(&mut got).await.expect("read back");
        assert_eq!(&got, b"pong");
    }
}
