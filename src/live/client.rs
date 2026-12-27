use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::{Mutex, RwLock, Semaphore};

use super::protocol::{Command, Response, is_cacheable, is_read_only, timeout_for};
use crate::config::Config;
use crate::error::{Applied, Error, Result};

/// One socket to the Remote Script.
struct Conn {
    stream: BufReader<TcpStream>,
}

impl Conn {
    async fn connect(cfg: &Config) -> Result<Self> {
        let addr = cfg.addr();
        let stream = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(&addr))
            .await
            .map_err(|_| Error::Connect {
                addr: addr.clone(),
                source: std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "connect timed out after 5s",
                ),
            })?
            .map_err(|source| Error::Connect { addr, source })?;
        // Commands are small and latency matters far more than packet count.
        let _ = stream.set_nodelay(true);
        Ok(Self {
            stream: BufReader::with_capacity(256 * 1024, stream),
        })
    }

    /// Whether an idle socket can still carry a command. An idle connection
    /// has nothing to read, so data or end-of-file both mean it is finished.
    fn is_usable(&self) -> bool {
        self.stream.buffer().is_empty()
            && matches!(
                self.stream.get_ref().try_read(&mut [0u8; 1]),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock
            )
    }

    /// Send one newline-terminated command. The script only runs complete
    /// lines, so a failure here means the command was not applied.
    async fn send(&mut self, command: &str, id: u64, params: &Value) -> Result<()> {
        let mut line = serde_json::to_vec(&Command {
            kind: command,
            params,
            id,
        })
        .map_err(|e| Error::Protocol(format!("could not encode `{command}`: {e}")))?;
        line.push(b'\n');
        Ok(self.stream.get_mut().write_all(&line).await?)
    }

    async fn receive(&mut self, id: u64) -> Result<Value> {
        let mut line = Vec::new();
        self.stream.read_until(b'\n', &mut line).await?;
        if line.last() != Some(&b'\n') {
            return Err(Error::Disconnected(
                "the Remote Script closed the connection".to_string(),
            ));
        }
        let response: Response = serde_json::from_slice(&line).map_err(|e| {
            let preview: String = String::from_utf8_lossy(&line).chars().take(200).collect();
            Error::Protocol(format!("{e} (near: {preview})"))
        })?;
        if response.id.is_some_and(|got| got != id) {
            return Err(Error::Protocol("the reply belongs to another command".to_string()));
        }
        if response.is_error() {
            return Err(Error::Live(response.error_message()));
        }
        Ok(response.result)
    }
}

struct CacheEntry {
    stored: Instant,
    value: Value,
}

/// Pooled, async client for the Ableton Live Remote Script.
///
/// The Remote Script serves every connection from Live's display tick and
/// answers one command at a time on each, so several sockets let quick commands
/// through while a long one (metering, a probe) is still running.
pub struct LiveClient {
    cfg: Config,
    idle: Mutex<Vec<Conn>>,
    permits: Semaphore,
    next_id: AtomicU64,
    cache: Mutex<HashMap<String, CacheEntry>>,
    script_info: RwLock<Option<Value>>,
}

impl LiveClient {
    pub fn new(cfg: Config) -> Arc<Self> {
        Arc::new(Self {
            permits: Semaphore::new(cfg.pool_size),
            idle: Mutex::new(Vec::with_capacity(cfg.pool_size)),
            cfg,
            next_id: AtomicU64::new(1),
            cache: Mutex::new(HashMap::new()),
            script_info: RwLock::new(None),
        })
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    /// Run a command, transparently reconnecting if a pooled socket went stale
    /// (Live restarted, the Control Surface was re-selected, ...).
    pub async fn send(&self, command: &str, params: Value) -> Result<Value> {
        if is_cacheable(command)
            && let Some(hit) = self.cache_get(command, &params).await
        {
            tracing::debug!(command, "browser cache hit");
            return Ok(hit);
        }

        let result = self.send_uncached(command, &params).await?;

        if is_cacheable(command) {
            self.cache_put(command, &params, &result).await;
        }
        Ok(result)
    }

    async fn send_uncached(&self, command: &str, params: &Value) -> Result<Value> {
        let _permit = self
            .permits
            .acquire()
            .await
            .map_err(|_| Error::Disconnected("client is shutting down".to_string()))?;

        let timeout = timeout_for(command, self.cfg.timeout);

        // A failed send was never applied, so any command may try again. Once a
        // command is sent it may have been applied, so only reads are repeated.
        let mut retried = false;
        loop {
            let mut conn = self.take_conn().await?;
            let id = self.next_id.fetch_add(1, Ordering::Relaxed);

            let mut sent = false;
            let exchange = async {
                conn.send(command, id, params).await?;
                sent = true;
                conn.receive(id).await
            };
            // Dropping the connection on a timeout also tells the script to
            // discard the command if it has not started.
            let Ok(outcome) = tokio::time::timeout(timeout, exchange).await else {
                return Err(Error::Timeout {
                    command: command.to_string(),
                    timeout,
                    applied: Applied::after_sending(command),
                });
            };
            match outcome {
                Ok(value) => {
                    self.put_conn(conn).await;
                    return Ok(value);
                }
                Err(e @ Error::Live(_)) => {
                    self.put_conn(conn).await;
                    return Err(e);
                }
                Err(e) if e.is_connection_level() && !retried && (!sent || is_read_only(command)) => {
                    tracing::debug!(command, error = %e, "retrying on a fresh connection");
                    retried = true;
                }
                Err(e) if sent && !is_read_only(command) => {
                    return Err(Error::Unconfirmed {
                        command: command.to_string(),
                        reason: e.to_string(),
                    });
                }
                Err(e) => return Err(e),
            }
        }
    }

    async fn take_conn(&self) -> Result<Conn> {
        let mut idle = self.idle.lock().await;
        while let Some(conn) = idle.pop() {
            if conn.is_usable() {
                return Ok(conn);
            }
        }
        drop(idle);
        Conn::connect(&self.cfg).await
    }

    async fn put_conn(&self, conn: Conn) {
        let mut idle = self.idle.lock().await;
        if idle.len() < self.cfg.pool_size {
            idle.push(conn);
        }
    }

    /// Drop every pooled socket. Used by `doctor` and on shutdown.
    pub async fn disconnect(&self) {
        self.idle.lock().await.clear();
    }

    // ── Handshake ────────────────────────────────────────────────────────────

    /// Ask the Remote Script who it is. Cached until a check finds it lacking.
    pub async fn script_info(&self) -> Result<Value> {
        if let Some(info) = self.script_info.read().await.clone() {
            return Ok(info);
        }
        let info = self.send_uncached("get_script_info", &Value::Null).await?;
        *self.script_info.write().await = Some(info.clone());
        Ok(info)
    }

    /// Whether the connected script advertises a given command.
    ///
    /// Scripts predating the capability list report nothing, in which case we
    /// let the call through and surface the script's own "unknown command"
    /// error rather than guessing.
    ///
    /// A cached "no" is re-asked, in case the script has been updated since.
    pub async fn has_capability(&self, name: &str) -> bool {
        let lists = |info: &Value| match info.get("capabilities").and_then(|c| c.as_array()) {
            Some(caps) => caps.iter().any(|c| c.as_str() == Some(name)),
            None => true,
        };
        let cached = self.script_info.read().await.clone();
        if cached.as_ref().is_some_and(lists) {
            return true;
        }
        match self.send_uncached("get_script_info", &Value::Null).await {
            Ok(info) => {
                let listed = lists(&info);
                *self.script_info.write().await = Some(info);
                listed
            }
            Err(_) => true,
        }
    }

    /// Whether the connected script sets `features.<name>`.
    ///
    /// A cached "no" is re-asked once, so a script updated while this process
    /// runs is noticed. A script too old to answer `get_script_info` has no
    /// features at all.
    pub async fn has_feature(&self, name: &str) -> Result<bool> {
        let on = |info: &Value| {
            info.get("features")
                .and_then(|f| f.get(name))
                .and_then(Value::as_bool)
                .unwrap_or(false)
        };
        if self.script_info.read().await.as_ref().is_some_and(on) {
            return Ok(true);
        }
        match self.send_uncached("get_script_info", &Value::Null).await {
            Ok(info) => {
                let supported = on(&info);
                *self.script_info.write().await = Some(info);
                Ok(supported)
            }
            Err(Error::Live(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    // ── Browser cache ────────────────────────────────────────────────────────

    fn cache_key(command: &str, params: &Value) -> String {
        format!("{command}\u{1}{params}")
    }

    async fn cache_get(&self, command: &str, params: &Value) -> Option<Value> {
        let key = Self::cache_key(command, params);
        let mut cache = self.cache.lock().await;
        match cache.get(&key) {
            Some(entry) if entry.stored.elapsed() < self.cfg.browser_cache_ttl => {
                Some(entry.value.clone())
            }
            Some(_) => {
                cache.remove(&key);
                None
            }
            None => None,
        }
    }

    async fn cache_put(&self, command: &str, params: &Value, value: &Value) {
        self.cache.lock().await.insert(
            Self::cache_key(command, params),
            CacheEntry {
                stored: Instant::now(),
                value: value.clone(),
            },
        );
    }

    pub async fn clear_cache(&self) {
        self.cache.lock().await.clear();
    }
}
