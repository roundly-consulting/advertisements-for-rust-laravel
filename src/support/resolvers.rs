//! Placement and category references to keys (the PHP `PlacementResolver` / `CategoryResolver`):
//! a model or an id as is, a slug of a kept row, else a canonical digit-only string of up to 18
//! digits as the id of a kept row.

use package_toolkit_for_rust_laravel::reference;

use crate::data::{CategoryRef, PlacementRef};
use crate::error::AdvertisementsError;
use crate::models::{Category, Placement};

/// Whether `value` may be a key: 1–18 ASCII digits in canonical form (the PHP `KeyString::isKey`).
pub(crate) fn is_key(value: &str) -> bool {
    int_key(value).is_some()
}

/// The id a digit-only reference names: canonical (no leading zero, sign or space) and at most
/// 18 digits, as the PHP twin's `KeyString::isKey`, so one row never answers to many spellings.
fn int_key(value: &str) -> Option<i64> {
    if value.len() > 18 {
        return None;
    }
    reference::parse_int_key(value)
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
            if by_slug.is_some() {
                return Ok(by_slug);
            }
            let Some(id) = int_key(key) else {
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
            if by_slug.is_some() {
                return Ok(by_slug);
            }
            let Some(id) = int_key(key) else {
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
        assert!(is_key("0"));
        for padded in ["05", "+5", " 5", "5 ", "007"] {
            assert!(!is_key(padded), "{padded:?}");
        }
    }
}
