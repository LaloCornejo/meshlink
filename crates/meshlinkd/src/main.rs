//! meshlink target daemon.
//!
//! M0 only speaks the echo protocol so transport work can be tested before
//! pairing and injection exist.

mod clipboard_sync;
mod edge;
mod pair_client;
mod pairing;
mod rate_limit;
mod store;
mod target;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "meshlinkd", about = "meshlink target daemon")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Advertise over Bonjour and accept WebSocket connections.
    Serve {
        /// Friendly name shown to controllers.
        #[arg(long, default_value = "meshlink target")]
        name: String,
        /// Control port.
        #[arg(long, default_value_t = meshlink_proto::CONTROL_PORT)]
        port: u16,
    },
    /// Advertise and accept authenticated controllers.
    Target {
        /// Friendly name shown to controllers.
        #[arg(long, default_value = "meshlink target")]
        name: String,
        /// Control port.
        #[arg(long, default_value_t = meshlink_proto::CONTROL_PORT)]
        port: u16,
    },
    /// Print local state and permissions.
    Doctor,
    /// Forward local input to a paired neighbor at a screen edge.
    Edge {
        /// Local edge that leads to the neighbor: left, right, top, or bottom.
        #[arg(long, default_value = "right", value_parser = ["left", "right", "top", "bottom"])]
        edge: String,
        /// Internal monitor boundary in virtual-desktop pixels.
        #[arg(long)]
        at_x: Option<i32>,
    },
    /// Pair with another daemon using its meshlink:// link.
    PairClient {
        #[arg(long)]
        link: String,
        #[arg(long, default_value = "Mac")]
        name: String,
        /// Skip the local Enter prompt.
        #[arg(long)]
        yes: bool,
    },
    /// Print a pairing QR code and accept one controller.
    Pair {
        /// Friendly name shown to controllers.
        #[arg(long, default_value = "meshlink target")]
        name: String,
        /// Control port.
        #[arg(long, default_value_t = meshlink_proto::CONTROL_PORT)]
        port: u16,
        /// Port the target listens on for sessions.
        #[arg(long, default_value_t = meshlink_proto::CONTROL_PORT)]
        target_port: u16,
        /// Address to put in the QR code. Detected from the default route.
        #[arg(long)]
        host: Option<String>,
        /// Accept without waiting for Enter. For automated tests only.
        #[arg(long)]
        yes: bool,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    match Cli::parse().command {
        Command::Serve { name, port } => {
            let advertisement = meshlink_net::advertise(&name, port, 0)?;
            tracing::info!(
                service = %advertisement.fullname,
                port,
                "advertising meshlink target"
            );
            meshlink_net::run_echo_server(port).await
        }
        Command::Target { name, port } => target::run(name, port).await,
        Command::Doctor => {
            println!("protocol     {}", meshlink_proto::PROTOCOL_VERSION);
            println!("data         {}", store::data_dir()?.display());
            let identity = store::load_or_create_identity()?;
            println!(
                "device       {}",
                hex::encode(identity.public().fingerprint())
            );
            println!("peers        {}", store::PeerStore::load()?.peers.len());
            println!(
                "accessibility {}",
                if meshlink_input::accessibility_trusted() {
                    "granted"
                } else {
                    "MISSING: add this binary in System Settings > Privacy & Security > Accessibility"
                }
            );
            println!(
                "ffmpeg       {}",
                if meshlink_capture::ffmpeg_available() {
                    "available"
                } else {
                    "missing"
                }
            );
            println!(
                "screen       {}",
                if meshlink_capture::screen_recording_trusted() {
                    "granted"
                } else {
                    "MISSING: grant Screen Recording in System Settings"
                }
            );
            for display in meshlink_input::displays() {
                println!(
                    "display {}  {}x{} at ({}, {}) primary={}",
                    display.id,
                    display.width,
                    display.height,
                    display.x,
                    display.y,
                    display.primary
                );
            }
            Ok(())
        }
        Command::Edge { edge, at_x } => edge::run(&edge, at_x).await,
        Command::PairClient { link, name, yes } => pair_client::run(&link, &name, yes).await,
        Command::Pair {
            name,
            port,
            target_port,
            host,
            yes,
        } => pairing::run(name, port, target_port, host, yes).await,
    }
}
