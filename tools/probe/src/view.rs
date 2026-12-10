//! Request an MJPEG view from the target and save frames.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use meshlink_net::input::InputSealer;
use meshlink_net::media::MediaOpener;
use meshlink_proto::{
    ControlMessage, InputKind, InputPacket, VideoStart, VideoStop, MEDIA_FLAG_LAST,
};
use tokio::net::UdpSocket;
use url::Url;

use crate::session;

pub async fn run(frames: u32, seconds: u64, codec: &str, out: &PathBuf) -> Result<()> {
    std::fs::create_dir_all(out).with_context(|| format!("create {}", out.display()))?;
    let (mut control, target, keys) = session::connect().await?;
    let parsed = Url::parse(&target.url).context("target url")?;
    let host = parsed.host_str().ok_or_else(|| anyhow!("no host"))?;
    let destination = format!("{host}:{}", meshlink_proto::DATA_PORT);

    let socket = UdpSocket::bind(("0.0.0.0", 0)).await?;
    let input = InputSealer::new(&keys.input_c2s);
    let registration = InputPacket {
        kind: InputKind::Move,
        sequence: 1,
        timestamp_ms: 0,
        display: 0,
        flags: 0,
        x: 32_768,
        y: 32_768,
        aux: 0,
    };
    socket
        .send_to(&input.seal(&registration)?, &destination)
        .await?;
    tokio::time::sleep(Duration::from_millis(150)).await;

    control
        .send(&ControlMessage::VideoStart(VideoStart {
            fps: 10,
            quality: 70,
            codec: codec.to_owned(),
        }))
        .await?;

    if let Ok(Ok(ControlMessage::Error(error))) =
        tokio::time::timeout(Duration::from_millis(500), control.recv()).await
    {
        bail!("target error: {} {}", error.code, error.message);
    }

    let mut opener = MediaOpener::new(&keys.media_s2c);
    let mut buffer = vec![0_u8; 65_535];

    if codec.eq_ignore_ascii_case("h264") {
        let deadline = Instant::now() + Duration::from_secs(seconds.max(1));
        let mut stream = Vec::new();
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match tokio::time::timeout(remaining, socket.recv_from(&mut buffer)).await {
                Ok(Ok((length, _))) => {
                    if let Ok((_header, payload)) = opener.open(&buffer[..length]) {
                        stream.extend_from_slice(&payload);
                    }
                }
                _ => break,
            }
        }
        let path = out.join("stream.h264");
        std::fs::write(&path, &stream)?;
        control
            .send(&ControlMessage::VideoStop(VideoStop {}))
            .await?;
        println!("h264 stream: {} bytes -> {}", stream.len(), path.display());
        return Ok(());
    }

    let mut pending = Vec::new();
    let mut saved = 0_u32;

    while saved < frames {
        let (length, _) =
            tokio::time::timeout(Duration::from_secs(10), socket.recv_from(&mut buffer))
                .await
                .map_err(|_| {
                    anyhow!(
                        "no video frames arrived; check Screen Recording permission on the target"
                    )
                })??;
        let (header, payload) = match opener.open(&buffer[..length]) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("dropped media packet: {error}");
                continue;
            }
        };
        pending.extend_from_slice(&payload);
        if header.flags & MEDIA_FLAG_LAST != 0 {
            let path = out.join(format!("frame-{saved:04}.jpg"));
            std::fs::write(&path, &pending)?;
            println!(
                "frame {saved}: {} bytes -> {}",
                pending.len(),
                path.display()
            );
            pending.clear();
            saved += 1;
        }
    }

    control
        .send(&ControlMessage::VideoStop(VideoStop {}))
        .await?;
    println!("saved {saved} frames to {}", out.display());
    Ok(())
}
