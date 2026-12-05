use laravel::model::model;
use laravel::time::Timestamp;

use crate::data::Meta;

/// A join row: an advertisement runs in a placement (`advertisement_placement`, with pivot meta
/// and timestamps).
#[model(table = "advertisement_placement", morph = "advertisement_placement_row")]
pub struct AdvertisementPlacement {
    /// The key.
    pub id: i64,
    /// The advertisement.
    pub advertisement_id: i64,
    /// The placement.
    pub placement_id: i64,
    /// Pivot meta.
    pub meta: Option<Meta>,
    /// Created.
    pub created_at: Option<Timestamp>,
    /// Updated.
    pub updated_at: Option<Timestamp>,
}
