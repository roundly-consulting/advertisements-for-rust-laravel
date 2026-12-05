//! `laravel advertisements:prune`.

use laravel::console::{Console, command};

use crate::actions::PruneExpiredAdvertisements;

/// Delete expired advertisements for good, trashed ones too (the PHP model's `Prunable`).
#[command("advertisements:prune")]
pub async fn prune(
    /// How many advertisements to load per batch.
    #[arg(long, default_value_t = 1000)]
    chunk: u64,
    console: &mut Console,
) -> laravel::Result<()> {
    let pruned = PruneExpiredAdvertisements::new()
        .execute(chunk)
        .await
        .map_err(crate::error::framework)?;
    console.info(format!("Pruned {pruned} advertisement(s)."));
    Ok(())
}
