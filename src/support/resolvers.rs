//! Placement and category references to keys (the PHP `PlacementResolver` / `CategoryResolver`):
//! a model or an id as is, a slug of a kept row, else a digit-only string of up to 18 digits as
//! the id of a kept row.

use crate::data::{CategoryRef, PlacementRef};
use crate::error::AdvertisementsError;
use crate::models::{Category, Placement};

/// Whether `value` may be a key: 1–18 ASCII digits (the PHP `KeyString::isKey`).
pub(crate) fn is_key(value: &str) -> bool {
    !value.is_empty() && value.len() <= 18 && value.bytes().all(|byte| byte.is_ascii_digit())
}

/// The placement's key; none for an unknown slug or id string.
pub(crate) async fn placement_key(placement: &PlacementRef) -> Result<Option<i64>, AdvertisementsError> {
    match placement {
        PlacementRef::Model { id, .. } | PlacementRef::Id(id) => Ok(Some(*id)),
        PlacementRef::Key(key) => {
            let by_slug = Placement::query()
                .filter(Placement::slug.eq(key.clone()) & Placement::kept())
                .value(Placement::id)
                .await?;
            if by_slug.is_some() || !is_key(key) {
                return Ok(by_slug);
            }
            let Ok(id) = key.parse::<i64>() else {
                return Ok(None);
            };
            Ok(Placement::query()
                .filter(Placement::id.eq(id) & Placement::kept())
                .value(Placement::id)
                .await?)
        }
    }
}

/// The placement itself (a kept one; a model reference is reloaded).
pub(crate) async fn placement(placement: &PlacementRef) -> Result<Option<Placement>, AdvertisementsError> {
    let Some(key) = placement_key(placement).await? else {
        return Ok(None);
    };
    Ok(Placement::query()
        .filter(Placement::id.eq(key) & Placement::kept())
        .first()
        .await?)
}

/// The keys of the placements that resolve, in order (unknown ones skipped).
pub(crate) async fn placement_keys(placements: &[PlacementRef]) -> Result<Vec<i64>, AdvertisementsError> {
    let mut keys = Vec::new();
    for placement in placements {
        if let Some(key) = placement_key(placement).await? {
            keys.push(key);
        }
    }
    Ok(keys)
}

/// The category's key; none for an unknown slug or id string.
pub(crate) async fn category_key(category: &CategoryRef) -> Result<Option<i64>, AdvertisementsError> {
    match category {
        CategoryRef::Model(id) | CategoryRef::Id(id) => Ok(Some(*id)),
        CategoryRef::Key(key) => {
            let by_slug = Category::query()
                .filter(Category::slug.eq(key.clone()) & Category::kept())
                .value(Category::id)
                .await?;
            if by_slug.is_some() || !is_key(key) {
                return Ok(by_slug);
            }
            let Ok(id) = key.parse::<i64>() else {
                return Ok(None);
            };
            Ok(Category::query()
                .filter(Category::id.eq(id) & Category::kept())
                .value(Category::id)
                .await?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_short_digit_strings() {
        assert!(is_key("12345"));
        assert!(is_key("123456789012345678"));
        assert!(!is_key("1234567890123456789"));
        assert!(!is_key(""));
        assert!(!is_key("12a"));
        assert!(!is_key("-1"));
    }
}
