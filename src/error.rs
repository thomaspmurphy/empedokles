use std::time::Duration;

const MAY_HAVE_APPLIED: &str =
    "It may still have been applied, so check the set before trying again";

/// What a caller should assume about a command that got no answer.
#[derive(Debug)]
pub enum Applied {
    No,
    Maybe,
}

impl Applied {
    pub fn after_sending(command: &str) -> Self {
        if crate::live::protocol::is_read_only(command) {
            Self::No
        } else {
            Self::Maybe
        }
    }
}

impl std::fmt::Display for Applied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::No => Ok(()),
            Self::Maybe => write!(f, ". {MAY_HAVE_APPLIED}"),
        }
    }
}

/// Everything that can go wrong between the MCP server and Ableton Live.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not reach Ableton Live at {addr}: {source}. Is Live running with the Empedokles Control Surface selected in Settings > Tempo & MIDI? If it is not in that list, install it with the `install_remote_script` tool or `empedokles setup`.")]
    Connect {
        addr: String,
        #[source]
        source: std::io::Error,
    },

    #[error("connection to Ableton Live was lost: {0}")]
    Disconnected(String),

    #[error("Ableton Live did not answer `{command}` within {}s{applied}", timeout.as_secs_f32())]
    Timeout {
        command: String,
        timeout: Duration,
        applied: Applied,
    },

    /// The connection failed after an edit was sent, so its outcome is unknown.
    #[error("no confirmation for `{command}`: {reason}. {MAY_HAVE_APPLIED}")]
    Unconfirmed { command: String, reason: String },

    /// The Remote Script ran the command and reported a failure. This is a
    /// user-facing problem (bad index, occupied slot, ...), not a bug.
    #[error("{0}")]
    Live(String),

    #[error("malformed response from the Remote Script: {0}")]
    Protocol(String),

    #[error("unknown tool `{0}`")]
    UnknownTool(String),

    #[error("invalid arguments for `{tool}`: {reason}")]
    BadArguments { tool: String, reason: String },

    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl Error {
    /// Whether the socket is unusable and must not be returned to the pool.
    pub fn is_connection_level(&self) -> bool {
        matches!(
            self,
            Error::Connect { .. } | Error::Disconnected(_) | Error::Timeout { .. } | Error::Io(_)
        )
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
