//! Controller side of the first pairing, used to test the target without iOS.

use anyhow::Result;

/// Parse a `meshlink://pair` link and pair with that target.
pub async fn run(link: &str, name: &str, yes: bool) -> Result<()> {
    let identity = crate::store::load_or_create_identity()?;
    let target = meshlink_net::pair_client::pair(link, name, &identity, yes).await?;
    crate::store::save_target(&crate::store::TargetRecord {
        device_id: target.device_id.clone(),
        name: target.name,
        signing: target.signing,
        agreement: target.agreement,
        url: format!("ws://{}:{}", target.host, target.port),
    })?;
    println!(
        "paired with {}; state in {}",
        target.device_id,
        crate::store::path_display()
    );
    Ok(())
}
