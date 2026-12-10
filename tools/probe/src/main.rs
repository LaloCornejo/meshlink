//! Transport probe for M0.
//!
//! Three verbs:
//! - `serve` advertises and echoes.
//! - `browse` discovers peers.
//! - `echo` connects to a peer and checks the round trip.

mod clipboard;
mod file;
mod input;
mod pair;
mod session;
mod store;
mod view;

use std::time::Duration;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "meshlink-probe", about = "meshlink transport probe")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Advertise over Bonjour and echo WebSocket frames.
    Serve {
        #[arg(long, default_value = "meshlink probe")]
        name: String,
        #[arg(long, default_value_t = meshlink_proto::CONTROL_PORT)]
        port: u16,
    },
    /// List nearby peers.
    Browse {
        #[arg(long, default_value_t = 5)]
        seconds: u64,
    },
    /// Connect to a control endpoint and check one echo.
    Echo {
        #[arg(long)]
        url: String,
        #[arg(long, default_value = "meshlink-ping")]
        text: String,
    },
    /// Push or pull clipboard text.
    Clipboard {
        #[arg(long)]
        get: bool,
        #[arg(long)]
        text: Option<String>,
    },
    /// Request MJPEG frames from the paired target.
    View {
        #[arg(long, default_value_t = 3)]
        frames: u32,
        #[arg(long, default_value_t = 3)]
        seconds: u64,
        #[arg(long, default_value = "mjpeg")]
        codec: String,
        #[arg(long, default_value = "/tmp/meshlink-frames")]
        out: std::path::PathBuf,
    },
    /// Send a file to the paired target.
    File {
        #[arg(long)]
        path: std::path::PathBuf,
    },
    /// Send pointer samples and text to the paired target.
    Input {
        #[arg(long, default_value = "meshlink")]
        text: String,
        /// Sweep the pointer in a small circle.
        #[arg(long)]
        sweep: bool,
    },
    /// Reconnect to the paired target and exchange sealed pings.
    Session {
        #[arg(long, default_value_t = 5)]
        pings: u32,
    },
    /// Pair with a target using its meshlink:// link.
    Pair {
        #[arg(long)]
        link: String,
        #[arg(long, default_value = "meshlink probe")]
        name: String,
        /// Skip the local Enter prompt.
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
            println!("advertising {} on port {port}", advertisement.fullname);
            meshlink_net::run_echo_server(port).await
        }
        Command::Browse { seconds } => {
            let peers = meshlink_net::browse(Duration::from_secs(seconds))?;
            if peers.is_empty() {
                println!("no peers found in {seconds}s");
            }
            for peer in peers {
                let txt = peer.txt.as_ref().map_or_else(
                    || "-".to_owned(),
                    |t| format!("{} ({})", t.name, t.device_id),
                );
                println!(
                    "{}\t{}\t{}\t{}",
                    peer.instance,
                    peer.control_url().unwrap_or_else(|| "-".into()),
                    peer.host,
                    txt
                );
            }
            Ok(())
        }
        Command::Clipboard { get, text } => clipboard::run(get, text).await,
        Command::View {
            frames,
            seconds,
            codec,
            out,
        } => view::run(frames, seconds, &codec, &out).await,
        Command::File { path } => file::run(&path).await,
        Command::Input { text, sweep } => input::run(&text, sweep).await,
        Command::Session { pings } => session::run(pings).await,
        Command::Pair { link, name, yes } => pair::run(&link, &name, yes).await,
        Command::Echo { url, text } => {
            let started = std::time::Instant::now();
            let reply = meshlink_net::echo_once(&url, &text).await?;
            let elapsed = started.elapsed();
            println!("reply: {reply}");
            println!("roundtrip: {elapsed:?}");
            if reply != text {
                anyhow::bail!("echo mismatch: expected {text:?}, got {reply:?}");
            }
            Ok(())
        }
    }
}
