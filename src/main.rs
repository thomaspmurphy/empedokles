use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use rmcp::ServiceExt;
use rmcp::transport::stdio;

use empedokles::{AbletonServer, Config, LiveClient, ToolRegistry, install, setup, tools};

#[derive(Parser)]
#[command(
    name = "empedokles",
    version,
    about = "A fast MCP server for Ableton Live"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Serve MCP over stdio. This is what an MCP client runs. (Default.)
    Serve,

    /// Install the Remote Script and add empedokles to your MCP clients.
    Setup {
        /// Add it to every client found, without asking.
        #[arg(long, short)]
        yes: bool,

        /// Path to the User Library, if it cannot be found automatically.
        #[arg(long)]
        user_library: Option<PathBuf>,
    },

    /// Install only the Remote Script and the Hyperion devices into Ableton's User Library.
    Install {
        /// Path to the User Library, if it cannot be found automatically.
        #[arg(long)]
        user_library: Option<PathBuf>,
    },

    /// Check that Live is reachable and report what it is running.
    Doctor,

    /// List the tools this server exposes.
    Tools {
        /// Print the full JSON schema of every tool.
        #[arg(long)]
        schema: bool,
    },
}

fn main() -> Result<()> {
    // Logs must never touch stdout: that is the MCP transport.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "empedokles=info".into()),
        )
        .init();

    let cli = Cli::parse();
    let registry = || {
        Arc::new(ToolRegistry::new(tools::selected(
            std::env::var("EMPEDOKLES_TOOLSETS").ok().as_deref(),
        )))
    };

    match cli.command.unwrap_or(Command::Serve) {
        Command::Serve => runtime()?.block_on(serve(registry())),
        Command::Doctor => runtime()?.block_on(doctor(registry())),
        Command::Setup { yes, user_library } => run_setup(yes, user_library.as_deref()),
        Command::Install { user_library } => {
            install_script(user_library.as_deref())?;
            println!("\n{}", install::NEXT_STEPS);
            Ok(())
        }
        Command::Tools { schema } => list_tools(&registry(), schema),
    }
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("could not start the async runtime")
}

async fn serve(tools: Arc<ToolRegistry>) -> Result<()> {
    let config = Config::from_env();
    tracing::info!(
        addr = %config.addr(),
        pool = config.pool_size,
        tools = tools.len(),
        "empedokles starting"
    );

    let live = LiveClient::new(config);

    // Connect eagerly so the log says plainly whether Live is there, but do not
    // make it fatal: a client may start this server long before Live is open.
    match live.script_info().await {
        Ok(info) => tracing::info!(
            version = %info.get("script_version").and_then(|v| v.as_str()).unwrap_or("unknown"),
            "connected to the Empedokles Remote Script"
        ),
        Err(e) => tracing::warn!(error = %e, "not connected to Live yet; will retry per request"),
    }

    let service = AbletonServer::new(Arc::clone(&live), tools)
        .serve(stdio())
        .await
        .context("could not start the MCP stdio transport")?;

    service.waiting().await?;
    live.disconnect().await;
    Ok(())
}

async fn doctor(tools: Arc<ToolRegistry>) -> Result<()> {
    let config = Config::from_env();
    println!("empedokles {}", env!("CARGO_PKG_VERSION"));
    println!("  tools exposed:  {}", tools.len());
    println!("  Live address:   {}", config.addr());

    match install::locate_user_library() {
        Some(path) => {
            let script = path.join("Remote Scripts").join(install::SCRIPT_FOLDER).join("__init__.py");
            println!("  User Library:   {}", path.display());
            println!(
                "  Remote Script:  {}",
                if script.exists() {
                    format!("installed at {}", script.display())
                } else {
                    "not installed, run `empedokles install`".to_string()
                }
            );
        }
        None => println!("  User Library:   not found"),
    }

    let live = LiveClient::new(config);
    match live.script_info().await {
        Ok(info) => {
            println!("  Connection:     OK");
            println!(
                "  Script version: {} (this binary bundles {})",
                info.get("script_version").and_then(|v| v.as_str()).unwrap_or("unknown"),
                empedokles::REMOTE_SCRIPT_VERSION
            );
            let commands = info
                .get("capabilities")
                .and_then(|c| c.as_array())
                .map_or(0, Vec::len);
            println!("  Live commands:  {commands}");

            match live.send("get_session_info", serde_json::json!({})).await {
                Ok(session) => println!(
                    "  Open set:       {} tracks at {} BPM",
                    session.get("track_count").and_then(|v| v.as_u64()).unwrap_or(0),
                    session.get("tempo").and_then(|v| v.as_f64()).unwrap_or(0.0),
                ),
                Err(e) => println!("  Open set:       could not read ({e})"),
            }
        }
        Err(e) => {
            println!("  Connection:     FAILED");
            println!("  {e}");
        }
    }

    let max_devices = empedokles::max::client::MaxClient::default().devices().await;
    if max_devices.is_empty() {
        println!("  Hyperion:       no device running (needed only for the max_ tools)");
    }
    for device in max_devices {
        println!(
            "  Hyperion:       {} on track {}, port {} (this binary bundles {})",
            device["hyperion"].as_str().unwrap_or("unknown"),
            device["track"],
            device["port"],
            empedokles::max::adapter_version()
        );
    }

    live.disconnect().await;
    Ok(())
}

fn run_setup(yes: bool, user_library: Option<&Path>) -> Result<()> {
    install_script(user_library)?;
    println!();

    let home = dirs::home_dir().context("could not find your home folder")?;
    let config = dirs::config_dir().context("could not find your settings folder")?;
    let server = std::env::current_exe().context("could not find this program's own path")?;
    let can_ask = std::io::stdin().is_terminal();

    let clients = setup::find_clients(&home, &config);
    if clients.is_empty() {
        println!("No MCP client found. Set yours to run: {} serve", server.display());
    }
    for client in clients {
        if client.is_configured() {
            println!("{}: already set up", client.name);
        } else if yes || (can_ask && confirm(&format!("Add empedokles to {}?", client.name))?) {
            match client.add(&server) {
                Ok(()) => println!("{}: added, restart it to connect", client.name),
                Err(e) => println!("{}: not added, {e:#}", client.name),
            }
        } else if !can_ask {
            println!("{}: found, run `empedokles setup --yes` to add empedokles", client.name);
        }
    }
    println!("\n{}", install::NEXT_STEPS);
    Ok(())
}

fn confirm(question: &str) -> Result<bool> {
    print!("{question} [Y/n] ");
    std::io::stdout().flush()?;
    let mut answer = String::new();
    if std::io::stdin().read_line(&mut answer)? == 0 {
        return Ok(false);
    }
    Ok(matches!(answer.trim().to_lowercase().as_str(), "" | "y" | "yes"))
}

fn install_script(user_library: Option<&Path>) -> Result<()> {
    let installed = install::install(user_library)?;
    match &installed.replaced_version {
        Some(old) if old == empedokles::REMOTE_SCRIPT_VERSION => {
            println!("Remote Script already at {old}; rewrote it anyway.");
        }
        Some(old) => println!("Updated the Remote Script from {old} to {}.", empedokles::REMOTE_SCRIPT_VERSION),
        None => println!("Installed Remote Script {}.", empedokles::REMOTE_SCRIPT_VERSION),
    }
    println!("  {}", installed.path.display());
    println!("Installed the Hyperion devices {}.", empedokles::max::adapter_version());
    println!("  {}", installed.max_devices.display());
    Ok(())
}

fn list_tools(tools: &ToolRegistry, schema: bool) -> Result<()> {
    if schema {
        let all: Vec<_> = tools
            .all()
            .iter()
            .map(|t| {
                serde_json::json!({
                    "name": t.name,
                    "group": t.group,
                    "command": t.command,
                    "description": t.description,
                    "readOnly": t.read_only,
                    "destructive": t.destructive,
                    "inputSchema": t.input_schema(),
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&all)?);
        return Ok(());
    }

    let mut group = "";
    for tool in tools.all() {
        if tool.group != group {
            group = tool.group;
            println!("\n{group}");
        }
        let marker = if tool.read_only { " " } else if tool.destructive { "!" } else { "*" };
        let summary = tool.description.split(['.', '\n']).next().unwrap_or("");
        println!("  {marker} {:<32} {summary}.", tool.name);
    }
    println!("\n  (blank = read-only, * = modifies the set, ! = can discard work)");
    println!("  {} tools total", tools.len());
    Ok(())
}
