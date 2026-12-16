use laravel::db::{Condition, col};
use laravel::model::{Changes, Draft, Faker, Hooks, IntoCreate, create, factory, model, update};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::database::SoftDeletable;
use sluggable_for_rust_laravel::{ManualSlugPolicy, SlugDefinition, SlugOptions, Sluggable};

use crate::config::AdvertisementsConfig;
use crate::data::Meta;
use crate::error::AdvertisementsError;
use crate::models::category::title;
use crate::models::{Advertisement, AdvertisementPlacement, now};
use crate::translations::Translations;

/// A zone an ad renders in (a sidebar, a footer banner), with optional pixel dimensions and an
/// immutable string slug. Soft-deleted like the PHP twin's: filter [`Placement::kept`].
#[model(table = "placements", morph = "advertisement_placement", hooks)]
pub struct Placement {
    /// The key.
    pub id: i64,
    /// The slug.
    #[default]
    pub slug: String,
    /// The name per locale.
    pub name: Translations,
    /// The width in pixels.
    pub width: Option<i64>,
    /// The height in pixels.
    pub height: Option<i64>,
    /// Free-form meta.
    pub meta: Option<Meta>,
    /// Created.
    pub created_at: Option<Timestamp>,
    /// Updated.
    pub updated_at: Option<Timestamp>,
    /// Soft-deleted.
    pub deleted_at: Option<Timestamp>,
}

/// PHP's `SoftDeletes`: trashed rows stay out of slug lookups and route binding.
impl SoftDeletable for Placement {
    const DELETED_AT: Option<&'static str> = Some("deleted_at");
}

impl Sluggable for Placement {
    fn slug_options() -> SlugOptions<Self> {
        SlugOptions::new([SlugDefinition::new(Self::slug)
            .from(Self::name)
            .source_locale(AdvertisementsConfig::current().fallback_locale())
            .immutable()
            .manual(ManualSlugPolicy::Strict)
            .soft_deletes(Self::deleted_at)
            // The unique index covers trashed rows, whatever sluggable's global default says.
            .include_trashed(true)
            .route_key(true)])
    }
}

impl Hooks for Placement {
    async fn creating(draft: &mut Draft<Self>) -> laravel::Result<()> {
        sluggable_for_rust_laravel::creating(draft).await
    }

    async fn updating(&mut self, changes: &Changes<Self>) -> laravel::Result<()> {
        sluggable_for_rust_laravel::updating(self, changes).await
    }
}

impl Placement {
    /// Rows that aren't soft-deleted.
    #[must_use]
    pub fn kept() -> Condition {
        col("placements.deleted_at").is_null()
    }

    /// Soft-deleted rows only.
    #[must_use]
    pub fn only_trashed() -> Condition {
        col("placements.deleted_at").is_not_null()
    }

    /// The name in the current locale (with the configured fallback).
    #[must_use]
    pub fn localized_name(&self) -> Option<String> {
        let fallback = AdvertisementsConfig::current().optional_fallback_locale();
        self.name
            .translate(&super::locale(), fallback.as_deref())
            .map(str::to_owned)
    }

    /// The (kept) advertisements running in the placement, by id.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn advertisements(&self) -> Result<Vec<Advertisement>, AdvertisementsError> {
        let ids = AdvertisementPlacement::query()
            .filter(AdvertisementPlacement::placement_id.eq(self.id))
            .select_column(AdvertisementPlacement::advertisement_id);
        Ok(Advertisement::query()
            .filter(Advertisement::id.is_in(ids) & Advertisement::kept())
            .order_by(Advertisement::id.asc())
            .get()
            .await?)
    }

    /// Soft-deletes the placement: ads no longer run in it, their join rows stay.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn trash(&mut self) -> Result<(), AdvertisementsError> {
        let deleted_at = Some(now());
        // Quietly, as Eloquent's soft delete is a plain query update: no `Updated` event.
        update!(self { deleted_at }).quietly().await?;
        Ok(())
    }

    /// Restores a soft-deleted placement.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn restore(&mut self) -> Result<(), AdvertisementsError> {
        let deleted_at: Option<Timestamp> = None;
        update!(self { deleted_at }).await?;
        Ok(())
    }
}

/// Builds placements: a title-cased word, a unique slug, optional dimensions.
#[factory(Placement)]
pub struct PlacementFactory;

impl PlacementFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Placement> {
        let word = fake.word();
        let slug = format!("{}-{}", word.to_lowercase(), fake.number(1..=100_000));
        let name = Translations::single("en", title(&word));
        let width = fake.boolean(50).then(|| fake.number(100..=1000));
        let height = fake.boolean(50).then(|| fake.number(100..=1000));
        create!(Placement {
            slug,
            name,
            width,
            height
        })
    }
}
