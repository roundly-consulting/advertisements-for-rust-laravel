use std::str::FromStr;

use laravel::db::{Condition, col};
use laravel::model::{Changes, Draft, Faker, Hooks, IntoCreate, create, factory, model, update};
use laravel::numeric::Decimal;
use laravel::time::{SignedDuration, Timestamp};
use money_for_rust_laravel::{Money, MoneyColumns};
use package_toolkit_for_rust_laravel::database::SoftDeletable;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};
use sluggable_for_rust_laravel::{
    EmptySourcePolicy, LocaleFallback, SlugDefinition, SlugOptions, Sluggable, TargetLocales, UpdatePolicy,
};

use crate::config::AdvertisementsConfig;
use crate::data::Meta;
use crate::enums::{AdvertisementEventType, AdvertisementStatus};
use crate::error::AdvertisementsError;
use crate::keys::{self, AuthorId};
use crate::models::{AdvertisementEvent, Category, Placement, now};
use crate::targeting::Targeting;
use crate::translations::Translations;

/// An ad listing: a translatable name, description and slug, a money price, a category, an
/// author, placements, geo targeting and impression/click counters.
///
/// The PHP twin soft-deletes ads; Laravel Rust has no global scopes, so every package read
/// filters [`Advertisement::kept`] itself, and so should a host's own queries
/// (`Advertisement::query().filter(Advertisement::kept())`, or the API's `query()`).
#[model(morph = "advertisement", hooks)]
#[derive(PartialEq)]
pub struct Advertisement {
    /// The key.
    pub id: i64,
    /// The author's morph name.
    pub author_type: Option<String>,
    /// The author's key: an integer, or a UUID / ULID with the `uuid-keys` / `ulid-keys` feature.
    pub author_id: Option<AuthorId>,
    /// The name per locale.
    pub name: Translations,
    /// The slug per locale (generated from the name).
    #[default]
    pub slug: Translations,
    /// The category.
    pub category_id: Option<i64>,
    /// The description per locale.
    pub description: Option<Translations>,
    /// The price in minor units (with [`currency`](Self::currency)); read it with [`price`](Self::price).
    #[column("price")]
    #[serde(rename = "price")]
    pub price_minor: Option<Decimal>,
    /// The price's currency code.
    pub currency: Option<String>,
    /// Free-form meta.
    pub meta: Option<Meta>,
    /// The targeting rules (none: untargeted).
    pub targeting: Option<Targeting>,
    /// The radius center's latitude (indexed copy of the rules).
    pub target_latitude: Option<Decimal>,
    /// The radius center's longitude.
    pub target_longitude: Option<Decimal>,
    /// Impressions recorded.
    #[default]
    pub impressions_count: i64,
    /// Clicks recorded.
    #[default]
    pub clicks_count: i64,
    /// The status the dates gave at the last write (see [`effective_status`](Self::effective_status)).
    #[default]
    pub status: AdvertisementStatus,
    /// When it goes (or went) live.
    pub published_at: Option<Timestamp>,
    /// When it expires.
    pub expires_at: Option<Timestamp>,
    /// Created.
    pub created_at: Option<Timestamp>,
    /// Updated.
    pub updated_at: Option<Timestamp>,
    /// Soft-deleted.
    pub deleted_at: Option<Timestamp>,
}

/// PHP's `SoftDeletes`: trashed rows stay out of slug lookups and route binding.
impl SoftDeletable for Advertisement {
    const DELETED_AT: Option<&'static str> = Some("deleted_at");
}

impl Sluggable for Advertisement {
    fn slug_options() -> SlugOptions<Self> {
        let config = AdvertisementsConfig::current();
        SlugOptions::new([SlugDefinition::new(Self::slug)
            .from(Self::name)
            .locales(TargetLocales::Source)
            .on_update(UpdatePolicy::WhenSourceChanges)
            .when_empty_source(EmptySourcePolicy::Skip)
            .sequential_suffix(Some(2))
            .soft_deletes(Self::deleted_at)
            .include_trashed(true)
            .fallback(LocaleFallback::Any)
            .fallback_locale(Some(&config.fallback_locale()))
            .keep_history(config.slug_history)
            .route_key(true)])
    }
}

impl Hooks for Advertisement {
    async fn creating(draft: &mut Draft<Self>) -> laravel::Result<()> {
        sluggable_for_rust_laravel::creating(draft).await
    }

    async fn updating(&mut self, changes: &Changes<Self>) -> laravel::Result<()> {
        sluggable_for_rust_laravel::updating(self, changes).await
    }
}

impl Advertisement {
    /// Rows that aren't soft-deleted.
    #[must_use]
    pub fn kept() -> Condition {
        col("advertisements.deleted_at").is_null()
    }

    /// Soft-deleted rows only.
    #[must_use]
    pub fn only_trashed() -> Condition {
        col("advertisements.deleted_at").is_not_null()
    }

    fn not_archived() -> Condition {
        Self::status.ne(AdvertisementStatus::Archived)
    }

    /// Published by now and not archived (expired ones included).
    #[must_use]
    pub fn published() -> Condition {
        Self::published_at.is_not_null() & Self::published_at.le(Some(now())) & Self::not_archived()
    }

    /// Published and not expired: what is served.
    #[must_use]
    pub fn active() -> Condition {
        Self::published() & (Self::expires_at.is_null() | Self::expires_at.gt(Some(now())))
    }

    /// Published from a future moment, not archived.
    #[must_use]
    pub fn scheduled() -> Condition {
        Self::published_at.is_not_null() & Self::published_at.gt(Some(now())) & Self::not_archived()
    }

    /// Past the expiry, not archived.
    #[must_use]
    pub fn expired() -> Condition {
        Self::expires_at.is_not_null() & Self::expires_at.le(Some(now())) & Self::not_archived()
    }

    /// Never published, not archived.
    #[must_use]
    pub fn draft() -> Condition {
        Self::published_at.is_null() & Self::not_archived()
    }

    /// Archived.
    #[must_use]
    pub fn archived() -> Condition {
        Self::status.eq(AdvertisementStatus::Archived)
    }

    /// Written by `author` (none for a key the author columns can't hold: see
    /// [`AuthorId`](crate::AuthorId); an integer key only in canonical form).
    #[must_use]
    pub fn for_author(author: &ModelRef) -> Condition {
        match keys::parse(author) {
            Some(id) => Self::author_type.eq(Some(author.kind.clone())) & Self::author_id.eq(Some(id)),
            None => laravel::db::any(Vec::<Condition>::new()),
        }
    }

    /// The status the dates give now (the PHP accessor): archived stays archived; otherwise
    /// expired once the expiry has come, scheduled before the publish moment, published after
    /// it, draft without one.
    #[must_use]
    pub fn effective_status(&self) -> AdvertisementStatus {
        status_at(self.status, self.published_at, self.expires_at, now())
    }

    /// Whether it is published (by the dates, now).
    #[must_use]
    pub fn is_published(&self) -> bool {
        self.effective_status() == AdvertisementStatus::Published
    }

    /// Whether it is served: published and not expired.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.is_published() && self.expires_at.is_none_or(|expires| expires > now())
    }

    /// Whether it has expired.
    #[must_use]
    pub fn is_expired(&self) -> bool {
        self.effective_status() == AdvertisementStatus::Expired
    }

    /// Whether it is scheduled.
    #[must_use]
    pub fn is_scheduled(&self) -> bool {
        self.effective_status() == AdvertisementStatus::Scheduled
    }

    /// Whether it is archived.
    #[must_use]
    pub fn is_archived(&self) -> bool {
        self.effective_status() == AdvertisementStatus::Archived
    }

    /// Whether it is soft-deleted.
    #[must_use]
    pub fn trashed(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// The name in the current locale (with the configured fallback).
    #[must_use]
    pub fn localized_name(&self) -> Option<String> {
        self.name_in(&super::locale())
    }

    /// The name in `locale` (with the configured fallback).
    #[must_use]
    pub fn name_in(&self, locale: &str) -> Option<String> {
        let fallback = AdvertisementsConfig::current().optional_fallback_locale();
        self.name.translate(locale, fallback.as_deref()).map(str::to_owned)
    }

    /// The description in the current locale (with the configured fallback).
    #[must_use]
    pub fn localized_description(&self) -> Option<String> {
        self.description_in(&super::locale())
    }

    /// The description in `locale` (with the configured fallback).
    #[must_use]
    pub fn description_in(&self, locale: &str) -> Option<String> {
        let fallback = AdvertisementsConfig::current().optional_fallback_locale();
        self.description
            .as_ref()?
            .translate(locale, fallback.as_deref())
            .map(str::to_owned)
    }

    /// The slug in the current locale (with the configured fallback).
    #[must_use]
    pub fn localized_slug(&self) -> Option<String> {
        let fallback = AdvertisementsConfig::current().optional_fallback_locale();
        self.slug
            .translate(&super::locale(), fallback.as_deref())
            .map(str::to_owned)
    }

    /// The price, as money.
    ///
    /// # Errors
    ///
    /// A stored amount without a currency, or in an unregistered one.
    pub fn price(&self) -> Result<Option<Money>, AdvertisementsError> {
        Ok(MoneyColumns::read(
            "price",
            self.price_minor.as_ref(),
            self.currency.as_deref(),
        )?)
    }

    /// Stores the price (the PHP `$ad->price = …` through the money cast, then `save()`): the
    /// minor amount and the currency columns; `None` clears the amount and keeps the currency, as
    /// an update does. Like the PHP model's `save()`, no package event follows.
    ///
    /// # Errors
    ///
    /// An amount the column can't hold, an unregistered currency, or a database error.
    pub async fn set_price(&mut self, price: Option<&Money>) -> Result<(), AdvertisementsError> {
        let (price_minor, currency) = match price {
            Some(price) => {
                let (amount, code) = MoneyColumns::write("price", price)?;
                (Some(amount), Some(code))
            }
            None => (None, self.currency.clone()),
        };
        update!(self { price_minor, currency }).await?;
        Ok(())
    }

    /// The author, when it has one.
    #[must_use]
    pub fn author(&self) -> Option<ModelRef> {
        match (&self.author_type, self.author_id) {
            (Some(kind), Some(id)) => Some(ModelRef::new(kind.clone(), keys::to_ref(id))),
            _ => None,
        }
    }

    /// The ad as a host-facing reference.
    #[must_use]
    pub fn model_ref(&self) -> ModelRef {
        ModelRef::new(<Self as laravel::model::Model>::META.morph, RefKey::Int(self.id))
    }

    /// Impressions recorded.
    #[must_use]
    pub const fn impressions(&self) -> i64 {
        self.impressions_count
    }

    /// Clicks recorded.
    #[must_use]
    pub const fn clicks(&self) -> i64 {
        self.clicks_count
    }

    /// The click-through rate (clicks / impressions; 0 without impressions).
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // counters far below 2^52
    pub fn ctr(&self) -> f64 {
        if self.impressions_count > 0 {
            self.clicks_count as f64 / self.impressions_count as f64
        } else {
            0.0
        }
    }

    /// Impressions per stamped country code.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn impressions_by_country(&self) -> Result<Vec<(String, i64)>, AdvertisementsError> {
        AdvertisementEvent::counts_by_country(self.id, AdvertisementEventType::Impression).await
    }

    /// Clicks per stamped country code.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn clicks_by_country(&self) -> Result<Vec<(String, i64)>, AdvertisementsError> {
        AdvertisementEvent::counts_by_country(self.id, AdvertisementEventType::Click).await
    }
}

/// Relations and the PHP model's lifecycle sugar. The sugar goes through the API
/// ([`advertisements()`](crate::advertisements)), so a swapped-in fake records it.
///
/// `#[model]`'s own `delete()` removes the row for good, as Eloquent's `forceDelete()` would,
/// skipping the creatives and the event: soft-delete with [`trash`](Self::trash) and delete for
/// good with the API's [`force_delete`](crate::AdvertisementsApi::force_delete).
impl Advertisement {
    /// The (kept) category.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn category(&self) -> Result<Option<Category>, AdvertisementsError> {
        match self.category_id {
            Some(id) => Ok(Category::query()
                .filter(Category::id.eq(id) & Category::kept())
                .first()
                .await?),
            None => Ok(None),
        }
    }

    /// The (kept) placements the ad runs in, by id.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn placements(&self) -> Result<Vec<Placement>, AdvertisementsError> {
        crate::placements::of(self.id).await
    }

    /// The ad's tracking rows, by id.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn events(&self) -> Result<Vec<AdvertisementEvent>, AdvertisementsError> {
        Ok(AdvertisementEvent::query()
            .filter(AdvertisementEvent::advertisement_id.eq(self.id))
            .order_by(AdvertisementEvent::id.asc())
            .get()
            .await?)
    }

    /// Stores the targeting rules (the PHP `TargetingCast`): none, or rules that are empty, clear
    /// them (the ad is untargeted); the radius center is copied to `target_latitude` /
    /// `target_longitude`. Like the PHP model's `save()`, no package event follows.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn set_targeting(&mut self, targeting: Option<Targeting>) -> Result<(), AdvertisementsError> {
        let targeting = targeting.filter(|rules| !rules.is_empty());
        let center = targeting.as_ref().and_then(|rules| rules.center);
        let target_latitude = center.and_then(|center| decimal(center.latitude()));
        let target_longitude = center.and_then(|center| decimal(center.longitude()));
        update!(self {
            targeting,
            target_latitude,
            target_longitude,
        })
        .await?;
        Ok(())
    }

    /// Publishes the ad at `at` (default: now); the ad as saved.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn publish(&self, at: Option<Timestamp>) -> Result<Self, AdvertisementsError> {
        crate::advertisements().await?.publish(self, at).await
    }

    /// Takes the ad back to draft; the ad as saved.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn unpublish(&self) -> Result<Self, AdvertisementsError> {
        crate::advertisements().await?.unpublish(self).await
    }

    /// Sets the ad's expiry (default: now); the ad as saved.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn expire(&self, at: Option<Timestamp>) -> Result<Self, AdvertisementsError> {
        crate::advertisements().await?.expire(self, at).await
    }

    /// Archives the ad; the ad as saved.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn archive(&self) -> Result<Self, AdvertisementsError> {
        crate::advertisements().await?.archive(self).await
    }

    /// Soft-deletes the ad (the PHP model's `delete()`); the ad as saved.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn trash(&self) -> Result<Self, AdvertisementsError> {
        crate::advertisements().await?.delete(self).await
    }
}

/// A coordinate as the decimal column stores it.
fn decimal(value: f64) -> Option<Decimal> {
    Decimal::from_str(&value.to_string()).ok()
}

/// The status `published_at` and `expires_at` give at `now`, `stored` archived staying archived.
pub(crate) fn status_at(
    stored: AdvertisementStatus,
    published_at: Option<Timestamp>,
    expires_at: Option<Timestamp>,
    now: Timestamp,
) -> AdvertisementStatus {
    if stored == AdvertisementStatus::Archived {
        return AdvertisementStatus::Archived;
    }
    if expires_at.is_some_and(|expires| expires <= now) {
        return AdvertisementStatus::Expired;
    }
    match published_at {
        Some(published) if published > now => AdvertisementStatus::Scheduled,
        Some(_) => AdvertisementStatus::Published,
        None => AdvertisementStatus::Draft,
    }
}

/// Builds advertisements: a three-word name, a sentence, a EUR price; states `published`,
/// `scheduled`, `expired` and `archived` as the PHP factory's.
#[factory(Advertisement)]
pub struct AdvertisementFactory;

impl AdvertisementFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Advertisement> {
        let name = Translations::single(super::locale(), fake.words(3));
        let description = Some(Translations::single(super::locale(), fake.sentence()));
        let price_minor = Some(Decimal::from(fake.number(100..=10_000)));
        create!(Advertisement {
            name,
            description,
            price_minor,
            currency: Some("EUR".to_owned()),
            status: AdvertisementStatus::Draft,
        })
    }

    /// Published a day ago.
    #[must_use]
    pub fn published(self) -> Self {
        self.state(|ad, _| {
            ad.published_at(now() - SignedDuration::from_hours(24))
                .status(AdvertisementStatus::Published)
        })
    }

    /// Publishing tomorrow.
    #[must_use]
    pub fn scheduled(self) -> Self {
        self.state(|ad, _| {
            ad.published_at(now() + SignedDuration::from_hours(24))
                .status(AdvertisementStatus::Scheduled)
        })
    }

    /// Published two days ago, expired yesterday (the stored status stays `published`, as PHP's).
    #[must_use]
    pub fn expired(self) -> Self {
        self.state(|ad, _| {
            ad.published_at(now() - SignedDuration::from_hours(48))
                .expires_at(now() - SignedDuration::from_hours(24))
                .status(AdvertisementStatus::Published)
        })
    }

    /// Archived.
    #[must_use]
    pub fn archived(self) -> Self {
        self.state(|ad, _| ad.status(AdvertisementStatus::Archived))
    }
}
