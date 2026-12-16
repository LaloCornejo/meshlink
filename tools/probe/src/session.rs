//! Reconnect to a paired target, authenticate, and exchange sealed frames.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Result};
use meshlink_crypto::SessionKeys;
use meshlink_net::controller::{connect_controller, ClientControl};
use meshlink_proto::{ControlMessage, LeaseRequest, Ping};

use crate::store::TargetRecord;

/// Connect, authenticate, and return the sealed channel plus session keys.
pub async fn connect() -> Result<(ClientControl, TargetRecord, SessionKeys)> {
    let identity = crate::store::load_or_create_identity()?;
    let target = crate::store::load_target()?;
    let (control, keys) = connect_controller(
        &identity,
        &target.device_id,
        &target.signing,
        &target.url,
        "meshlink probe",
    )
    .await?;
    Ok((control, target, keys))
}

/// Ping the target and request one lease.
#[allow(clippy::too_many_lines)]
pub async fn run(pings: u32) -> Result<()> {
    let (mut control, target, _keys) = connect().await?;
    println!("authenticated with {}", target.name);

    for index in 0..pings {
        let stamp = now_ms();
        let started = Instant::now();
        control
            .send(&ControlMessage::Ping(Ping { ts_ms: stamp }))
            .await?;
        match control.recv().await? {
            ControlMessage::Pong(pong) if pong.ts_ms == stamp => {
                println!("pong {index} in {:?}", started.elapsed());
            }
            other => bail!("expected pong, got {other:?}"),
        }
        if index + 1 < pings {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    }

    control
        .send(&ControlMessage::LeaseRequest(LeaseRequest { lease: 1 }))
        .await?;
    match control.recv().await? {
        ControlMessage::LeaseGrant(grant) => println!(
            "lease {} granted to {} for {}ms",
            grant.lease, grant.owner, grant.ttl_ms
        ),
        other => bail!("expected lease_grant, got {other:?}"),
    }

    Ok(())
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}
