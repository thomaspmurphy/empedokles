//! Finding running Hyperion devices and sending them commands.
//!
//! Every open device listens on the first free port of a small range, so a set
//! can hold several. They are asked who they are on each call: devices come and
//! go as the user edits the set, and asking takes a few milliseconds.

use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

use crate::error::{Error, Result};

const PORTS: std::ops::Range<u16> = 9879..9895;
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(2);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(30);

pub struct MaxClient {
    ports: Vec<u16>,
}

impl Default for MaxClient {
    fn default() -> Self {
        Self::with_ports(PORTS.collect())
    }
}

impl MaxClient {
    pub fn with_ports(ports: Vec<u16>) -> Self {
        Self { ports }
    }

    /// Every running Hyperion device, as each describes itself.
    pub async fn devices(&self) -> Vec<Value> {
        let asked = self.ports.iter().map(|port| async move {
            exchange(*port, "get_info", &json!({}), DISCOVERY_TIMEOUT)
                .await
                .ok()
                .filter(|info| info.get("hyperion").is_some())
                .map(|mut info| {
                    info["port"] = json!(port);
                    info
                })
        });
        futures::future::join_all(asked).await.into_iter().flatten().collect()
    }

    /// The device to work in: the only one, or the one on the named track.
    pub async fn device(&self, wanted: Option<&str>) -> Result<Value> {
        let devices = self.devices().await;
        if devices.is_empty() {
            return Err(Error::Live(
                "no Hyperion device is running. Load \"Hyperion Audio Effect\", \"Hyperion Instrument\" or \
                 \"Hyperion MIDI Effect\" onto a track, with `get_browser_items_at_path` on \
                 \"user_library/Hyperion\" and `load_device`. If the folder is missing, call \
                 `install_remote_script`. It needs Max for Live and Live 12.2 or newer, and takes a few \
                 seconds to start after loading."
                    .to_string(),
            ));
        }
        let listed = devices
            .iter()
            .map(|d| {
                let detached = if d["detached"] == true { ", detached" } else { "" };
                format!("\"{}\" (port {}, {}{detached})", text(d, "track"), d["port"], text(d, "kind"))
            })
            .collect::<Vec<_>>()
            .join(", ");
        let mut matching = devices.into_iter().filter(|d| {
            // A copy Live has let go of is reached only by its port.
            let attached = d["detached"] != true;
            wanted.map_or(attached, |w| (attached && text(d, "track") == w) || d["port"].as_u64() == w.parse().ok())
        });
        match (matching.next(), matching.next()) {
            (Some(device), None) => Ok(device),
            (None, _) => Err(Error::Live(match wanted {
                Some(wanted) => format!("no Hyperion device on \"{wanted}\"; running: {listed}"),
                None => format!("only detached Hyperion devices are running, so pass `device` with a port: {listed}"),
            })),
            (Some(_), Some(_)) => Err(Error::Live(format!(
                "several Hyperion devices are running, so pass `device` with a track name or port: {listed}"
            ))),
        }
    }

    pub async fn send(&self, device: &Value, command: &str, params: &Value) -> Result<Value> {
        let port = device["port"].as_u64().and_then(|p| u16::try_from(p).ok()).unwrap_or_default();
        exchange(port, command, params, COMMAND_TIMEOUT).await
    }
}

fn text<'a>(device: &'a Value, key: &str) -> &'a str {
    device.get(key).and_then(Value::as_str).unwrap_or("?")
}

async fn exchange(port: u16, command: &str, params: &Value, timeout: Duration) -> Result<Value> {
    let talk = async {
        let stream = TcpStream::connect(("127.0.0.1", port)).await?;
        let mut stream = BufReader::new(stream);
        let mut line = json!({ "id": 1, "type": command, "params": params }).to_string();
        line.push('\n');
        stream.get_mut().write_all(line.as_bytes()).await?;

        let mut reply = String::new();
        stream.read_line(&mut reply).await?;
        if !reply.ends_with('\n') {
            return Err(Error::Live(format!(
                "the Hyperion device closed the connection during `{command}`; read the patch before trying again"
            )));
        }
        let mut reply: Value = serde_json::from_str(&reply)
            .map_err(|e| Error::Live(format!("unreadable reply from the Hyperion device: {e}")))?;
        if reply["status"] == "success" {
            Ok(reply["result"].take())
        } else {
            Err(Error::Live(text(&reply, "message").to_string()))
        }
    };
    tokio::time::timeout(timeout, talk).await.unwrap_or_else(|_| {
        Err(Error::Live(format!(
            "the Hyperion device did not answer `{command}` within {}s. It may still have been applied, so \
             read the patch before trying again",
            timeout.as_secs()
        )))
    })
}
