//! Relays local TCP connections to the server through a WebSocket on the
//! Cloudflare tunnel hostname. This is what `cloudflared access tcp` does, without
//! needing `cloudflared`.

use futures_util::{SinkExt, StreamExt};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;

pub const DEFAULT_HOST: &str = "psychos.aksisonline.com";
pub const DEFAULT_PORT: u16 = 25565;

/// Call once at startup (rustls needs an explicit crypto provider).
#[allow(deprecated)]
pub fn init_tls() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Off,
    Listening { port: u16 },
    Error(String),
}

#[derive(Default)]
struct Shared {
    state: Mutex<Option<State>>,
    active: AtomicUsize,
}

/// A running (or stopped) relay. Must be used inside a Tokio runtime.
pub struct Relay {
    host: String,
    shared: Arc<Shared>,
    task: Option<JoinHandle<()>>,
}

impl Relay {
    pub fn new(host: impl Into<String>) -> Self {
        Relay { host: host.into(), shared: Arc::new(Shared::default()), task: None }
    }

    pub fn state(&self) -> State {
        self.shared.state.lock().unwrap().clone().unwrap_or(State::Off)
    }

    pub fn active_connections(&self) -> usize {
        self.shared.active.load(Ordering::Relaxed)
    }

    /// Start listening on 127.0.0.1:port. If the port is taken, the state becomes an error.
    pub async fn start(&mut self, port: u16) {
        self.stop();
        match TcpListener::bind(("127.0.0.1", port)).await {
            Ok(listener) => {
                let port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
                *self.shared.state.lock().unwrap() = Some(State::Listening { port });
                let (host, shared) = (self.host.clone(), self.shared.clone());
                self.task = Some(tokio::spawn(async move {
                    loop {
                        let Ok((sock, _)) = listener.accept().await else { break };
                        let (host, shared) = (host.clone(), shared.clone());
                        tokio::spawn(async move {
                            shared.active.fetch_add(1, Ordering::Relaxed);
                            let _ = pipe(sock, &host).await;
                            shared.active.fetch_sub(1, Ordering::Relaxed);
                        });
                    }
                }));
            }
            Err(e) => {
                let msg = if e.kind() == std::io::ErrorKind::AddrInUse {
                    format!("Port {port} is already in use (is Minecraft or another server running on it?)")
                } else {
                    e.to_string()
                };
                *self.shared.state.lock().unwrap() = Some(State::Error(msg));
            }
        }
    }

    pub fn stop(&mut self) {
        if let Some(t) = self.task.take() {
            t.abort(); // drops the listener; open connections end when their tasks are dropped
        }
        *self.shared.state.lock().unwrap() = Some(State::Off);
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Copy bytes between one local TCP connection and one WebSocket.
async fn pipe(sock: TcpStream, host: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    sock.set_nodelay(true).ok();
    let (ws, _) = tokio_tungstenite::connect_async(format!("wss://{host}")).await?;
    let (mut ws_tx, mut ws_rx) = ws.split();
    let (mut rd, mut wr) = sock.into_split();

    let up = async {
        let mut buf = vec![0u8; 16 * 1024];
        loop {
            let n = rd.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            ws_tx.send(Message::binary(buf[..n].to_vec())).await?;
        }
        let _ = ws_tx.close().await;
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    };
    let down = async {
        while let Some(msg) = ws_rx.next().await {
            match msg? {
                Message::Binary(b) => wr.write_all(&b).await?,
                Message::Close(_) => break,
                _ => {}
            }
        }
        let _ = wr.shutdown().await;
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    };
    // Either side ending ends the whole connection.
    tokio::select! { r = up => r, r = down => r }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ServerStatus {
    pub version: String,
    pub online: u32,
    pub max: u32,
}

fn varint(mut n: u32) -> Vec<u8> {
    let mut v = Vec::new();
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            v.push(b);
            return v;
        }
        v.push(b | 0x80);
    }
}

fn packet(data: Vec<u8>) -> Vec<u8> {
    let mut v = varint(data.len() as u32);
    v.extend(data);
    v
}

fn read_varint(b: &[u8], i: &mut usize) -> Option<u32> {
    let (mut n, mut shift) = (0u32, 0);
    loop {
        let x = *b.get(*i)?;
        *i += 1;
        n |= ((x & 0x7f) as u32) << shift;
        if x & 0x80 == 0 {
            return Some(n);
        }
        shift += 7;
        if shift > 28 {
            return None;
        }
    }
}

/// Minecraft "server list ping" over the WebSocket. Proves the whole path works
/// and tells the player whether the server is up.
pub async fn ping(host: &str) -> Result<ServerStatus, String> {
    let work = async {
        let (ws, _) = tokio_tungstenite::connect_async(format!("wss://{host}")).await.map_err(|e| e.to_string())?;
        let (mut tx, mut rx) = ws.split();
        let mut hs = vec![0x00];
        hs.extend(varint(778));
        hs.extend(varint(host.len() as u32));
        hs.extend(host.as_bytes());
        hs.extend(DEFAULT_PORT.to_be_bytes());
        hs.extend(varint(1));
        let mut out = packet(hs);
        out.extend(packet(vec![0x00]));
        tx.send(Message::binary(out)).await.map_err(|e| e.to_string())?;
        let mut buf: Vec<u8> = Vec::new();
        while let Some(m) = rx.next().await {
            if let Message::Binary(b) = m.map_err(|e| e.to_string())? {
                buf.extend_from_slice(&b);
                let mut i = 0;
                if let Some(len) = read_varint(&buf, &mut i) {
                    if buf.len() - i >= len as usize {
                        let _id = read_varint(&buf, &mut i);
                        let sl = read_varint(&buf, &mut i).ok_or("bad reply")? as usize;
                        let json = std::str::from_utf8(buf.get(i..i + sl).ok_or("short reply")?).map_err(|e| e.to_string())?;
                        let _ = tx.close().await;
                        return parse_status(json).ok_or_else(|| "unexpected reply".to_string());
                    }
                }
            }
        }
        Err("connection closed before a reply".to_string())
    };
    tokio::time::timeout(std::time::Duration::from_secs(12), work)
        .await
        .map_err(|_| "timed out".to_string())?
}

fn num_after(json: &str, key: &str) -> Option<u32> {
    let i = json.find(key)? + key.len();
    let digits: String = json[i..].chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn parse_status(json: &str) -> Option<ServerStatus> {
    let v = json.find("\"name\"")?;
    let rest = &json[v + 6..];
    let q1 = rest.find('"')? + 1;
    let q2 = q1 + rest[q1..].find('"')?;
    Some(ServerStatus {
        version: rest[q1..q2].to_string(),
        online: num_after(json, "\"online\"")?,
        max: num_after(json, "\"max\"")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_status() {
        let j = r#"{"version":{"name":"26.4","protocol":778},"players":{"max":20,"online":3,"sample":[]},"description":{"text":"psychos"}}"#;
        assert_eq!(parse_status(j), Some(ServerStatus { version: "26.4".into(), online: 3, max: 20 }));
    }
    #[test]
    fn varint_roundtrip() {
        for n in [0u32, 1, 127, 128, 778, 300000] {
            let b = varint(n);
            let mut i = 0;
            assert_eq!(read_varint(&b, &mut i), Some(n));
        }
    }
}
