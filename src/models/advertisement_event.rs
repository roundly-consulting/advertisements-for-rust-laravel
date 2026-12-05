use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::data::Meta;
use crate::enums::AdvertisementEventType;
use crate::error::AdvertisementsError;
use crate::models::{Advertisement, Placement, now};

/// One impression or click: the ad, the placement (if known), the viewer's country (with geo
/// stamping on), when it happened and its meta (ip, user agent, referrer, location, custom keys).
#[model(table = "advertisement_events", morph = "advertisement_event")]
pub struct AdvertisementEvent {
    /// The key.
    pub id: i64,
    /// The advertisement.
    pub advertisement_id: i64,
    /// The placement it was shown in.
    pub placement_id: Option<i64>,
    /// The viewer's ISO country (geo stamping).
    pub country_code: Option<String>,
    /// Impression or click.
    pub r#type: AdvertisementEventType,
    /// When it happened.
    pub occurred_at: Timestamp,
    /// Context, custom and location meta.
    pub meta: Option<Meta>,
    /// Created.
    pub created_at: Option<Timestamp>,
    /// Updated.
    pub updated_at: Option<Timestamp>,
    /// The tracked advertisement (a relation, loaded on request).
    #[belongs_to]
    #[serde(skip)]
    pub advertisement: BelongsTo<Advertisement>,
}

impl AdvertisementEvent {
    /// The tracked advertisement, when it is kept (the PHP `advertisement` relation, which the
    /// soft-delete scope hides once the ad is trashed).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn tracked(&self) -> Result<Option<Advertisement>, AdvertisementsError> {
        Ok(Advertisement::query()
            .filter(Advertisement::id.eq(self.advertisement_id) & Advertisement::kept())
            .first()
            .await?)
    }

    /// The placement it was shown in, when it is kept (the PHP `placement` relation).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn placement(&self) -> Result<Option<Placement>, AdvertisementsError> {
        let Some(placement) = self.placement_id else {
            return Ok(None);
        };
        Ok(Placement::query()
            .filter(Placement::id.eq(placement) & Placement::kept())
            .first()
            .await?)
    }

    /// Counts per stamped country of `kind` rows for `advertisement`, by country code.
    pub(crate) async fn counts_by_country(
        advertisement: i64,
        kind: AdvertisementEventType,
    ) -> Result<Vec<(String, i64)>, AdvertisementsError> {
        let rows: Vec<(Option<String>, i64)> = laravel::db::table("advertisement_events")
            .filter(
                laravel::db::col("advertisement_id").eq(advertisement)
                    & laravel::db::col("type").eq(kind.as_str())
                    & laravel::db::col("country_code").is_not_null(),
            )
            .group_by(["country_code"])
            .order_by(laravel::db::col("country_code").asc())
            .select((laravel::db::col("country_code"), laravel::db::raw!("count(*)")))
            .get()
            .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(country, count)| country.map(|country| (country, count)))
            .collect())
    }
}

/// Builds tracking rows for a fresh advertisement; states `impression` and `click`.
#[factory(AdvertisementEvent)]
pub struct AdvertisementEventFactory;

impl AdvertisementEventFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<AdvertisementEvent> {
        let kind = if fake.boolean(50) {
            AdvertisementEventType::Impression
        } else {
            AdvertisementEventType::Click
        };
        create!(AdvertisementEvent {
            advertisement: Advertisement::factory(),
            r#type: kind,
            occurred_at: now(),
        })
    }

    /// An impression.
    #[must_use]
    pub fn impression(self) -> Self {
        self.state(|event, _| event.r#type(AdvertisementEventType::Impression))
    }

    /// A click.
    #[must_use]
    pub fn click(self) -> Self {
        self.state(|event, _| event.r#type(AdvertisementEventType::Click))
    }
}
