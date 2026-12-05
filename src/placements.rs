//! The join rows between advertisements and placements (Eloquent's `BelongsToMany` writes).

use laravel::model::create;

use crate::error::AdvertisementsError;
use crate::models::{AdvertisementPlacement, Placement, now};

/// The placement keys `advertisement` has join rows for (trashed placements too), by key.
pub(crate) async fn keys_of(advertisement: i64) -> Result<Vec<i64>, AdvertisementsError> {
    Ok(AdvertisementPlacement::query()
        .filter(AdvertisementPlacement::advertisement_id.eq(advertisement))
        .order_by(AdvertisementPlacement::placement_id.asc())
        .pluck(AdvertisementPlacement::placement_id)
        .await?)
}

/// Adds the join rows that are missing, each once.
pub(crate) async fn attach(advertisement: i64, keys: &[i64]) -> Result<(), AdvertisementsError> {
    let mut current = keys_of(advertisement).await?;
    for key in keys {
        if current.contains(key) {
            continue;
        }
        let now = Some(now());
        create!(AdvertisementPlacement {
            advertisement_id: advertisement,
            placement_id: *key,
            created_at: now,
            updated_at: now,
        })
        .await?;
        current.push(*key);
    }
    Ok(())
}

/// Removes the join rows for `keys` (none for an empty list).
pub(crate) async fn detach(advertisement: i64, keys: &[i64]) -> Result<(), AdvertisementsError> {
    if keys.is_empty() {
        return Ok(());
    }
    AdvertisementPlacement::query()
        .filter(
            AdvertisementPlacement::advertisement_id.eq(advertisement)
                & AdvertisementPlacement::placement_id.is_in(keys.to_vec()),
        )
        .delete()
        .await?;
    Ok(())
}

/// The kept placements `advertisement` runs in, by id.
pub(crate) async fn of(advertisement: i64) -> Result<Vec<Placement>, AdvertisementsError> {
    let keys = AdvertisementPlacement::query()
        .filter(AdvertisementPlacement::advertisement_id.eq(advertisement))
        .select_column(AdvertisementPlacement::placement_id);
    Ok(Placement::query()
        .filter(Placement::id.is_in(keys) & Placement::kept())
        .order_by(Placement::id.asc())
        .get()
        .await?)
}

/// Whether `advertisement` runs in the kept placement `key`.
pub(crate) async fn runs_in(advertisement: i64, key: i64) -> Result<bool, AdvertisementsError> {
    let joined = AdvertisementPlacement::query()
        .filter(
            AdvertisementPlacement::advertisement_id.eq(advertisement) & AdvertisementPlacement::placement_id.eq(key),
        )
        .exists()
        .await?;
    if !joined {
        return Ok(false);
    }
    Ok(Placement::query()
        .filter(Placement::id.eq(key) & Placement::kept())
        .exists()
        .await?)
}
