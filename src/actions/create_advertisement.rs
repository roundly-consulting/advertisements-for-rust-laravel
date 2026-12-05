use laravel::model::create;
use money_for_rust_laravel::MoneyColumns;

use super::author_columns;
use crate::data::AdvertisementData;
use crate::enums::AdvertisementStatus;
use crate::error::AdvertisementsError;
use crate::events::AdvertisementCreated;
use crate::models::advertisement::status_at;
use crate::models::{Advertisement, locale, now, second};
use crate::support::resolvers;
use crate::translations::Translations;

/// Creates an advertisement (the PHP `CreateAdvertisement`): the name and description in the
/// current locale, the category resolved (an unknown one is left empty), the slug generated, and
/// the status column snapshotting what the dates give. Dispatches [`AdvertisementCreated`].
#[derive(Debug, Clone, Copy, Default)]
pub struct CreateAdvertisement;

impl CreateAdvertisement {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Creates the ad `data` describes.
    ///
    /// # Errors
    ///
    /// A price the money library refuses, an author with a non-integer key, a slug error or a
    /// database error.
    pub async fn execute(&self, data: AdvertisementData) -> Result<Advertisement, AdvertisementsError> {
        let locale = locale();
        let name = Translations::single(locale.clone(), data.name.clone());
        let category_id = match data.category.flatten() {
            Some(category) => resolvers::category_key(&category).await?,
            None => None,
        };
        let description = data
            .description
            .flatten()
            .map(|description| Translations::single(locale.clone(), description));
        let (price_minor, currency) = match data.price.flatten() {
            Some(price) => {
                let (amount, code) = MoneyColumns::write("price", &price)?;
                (Some(amount), Some(code))
            }
            None => (None, None),
        };
        let (author_type, author_id) = match data.author.flatten() {
            Some(author) => {
                let (kind, id) = author_columns(&author)?;
                (Some(kind), Some(id))
            }
            None => (None, None),
        };
        let meta = data.meta.flatten();
        let published_at = data.published_at.flatten().map(second);
        let expires_at = data.expires_at.flatten().map(second);
        let status = status_at(AdvertisementStatus::Draft, published_at, expires_at, now());
        let advertisement = create!(Advertisement {
            author_type,
            author_id,
            name,
            category_id,
            description,
            price_minor,
            currency,
            meta,
            status,
            published_at,
            expires_at,
        })
        .await?;
        AdvertisementCreated {
            advertisement: advertisement.clone(),
        }
        .dispatch()
        .await?;
        Ok(advertisement)
    }
}
