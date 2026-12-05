//! The use cases, one struct each, with the PHP twin's names (plus the model methods PHP keeps on
//! Eloquent: restore, force delete and prune).

mod archive_advertisement;
mod attach_placements;
mod create_advertisement;
mod delete_advertisement;
mod detach_placements;
mod expire_advertisement;
mod force_delete_advertisement;
mod prune_expired_advertisements;
mod publish_advertisement;
pub(crate) mod record_advertisement_event;
mod record_click;
mod record_impression;
mod restore_advertisement;
mod sync_placements;
mod unpublish_advertisement;
mod update_advertisement;

pub use archive_advertisement::ArchiveAdvertisement;
pub use attach_placements::AttachPlacements;
pub use create_advertisement::CreateAdvertisement;
pub use delete_advertisement::DeleteAdvertisement;
pub use detach_placements::DetachPlacements;
pub use expire_advertisement::ExpireAdvertisement;
pub use force_delete_advertisement::ForceDeleteAdvertisement;
pub use prune_expired_advertisements::PruneExpiredAdvertisements;
pub use publish_advertisement::PublishAdvertisement;
pub use record_click::RecordClick;
pub use record_impression::RecordImpression;
pub use restore_advertisement::RestoreAdvertisement;
pub use sync_placements::SyncPlacements;
pub use unpublish_advertisement::UnpublishAdvertisement;
pub use update_advertisement::UpdateAdvertisement;

use laravel::db;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

use crate::error::{AdvertisementsError, framework};

pub(crate) async fn transaction<T>(
    work: impl AsyncFnOnce() -> Result<T, AdvertisementsError>,
) -> Result<T, AdvertisementsError> {
    db::transaction(async move |_tx| work().await.map_err(framework))
        .await
        .map_err(AdvertisementsError::lift)
}

/// The author's morph name and integer key.
pub(crate) fn author_columns(author: &ModelRef) -> Result<(String, i64), AdvertisementsError> {
    match author.id {
        RefKey::Int(id) => Ok((author.kind.clone(), id)),
        RefKey::String(ref key) => key
            .parse::<i64>()
            .ok()
            .filter(|_| key.bytes().all(|byte| byte.is_ascii_digit()))
            .map(|id| (author.kind.clone(), id))
            .ok_or_else(|| AdvertisementsError::UnsupportedKey(author.clone())),
    }
}
