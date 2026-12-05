use laravel::model::update;
use money_for_rust_laravel::MoneyColumns;

use super::author_columns;
use crate::data::AdvertisementData;
use crate::error::AdvertisementsError;
use crate::events::AdvertisementUpdated;
use crate::models::advertisement::status_at;
use crate::models::{Advertisement, locale, now, second};
use crate::support::resolvers;

/// Edits an advertisement (the PHP `UpdateAdvertisement`): the name in the current locale always,
/// every other field only when the data gives it (a description given as text is set in the
/// current locale, given as none clears every locale; a price sets its currency too, given as
/// none clears the amount). The status column re-snapshots the dates; an archived ad stays
/// archived. Dispatches [`AdvertisementUpdated`].
#[derive(Debug, Clone, Copy, Default)]
pub struct UpdateAdvertisement;

impl UpdateAdvertisement {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Applies `data` to `advertisement`; the ad as saved.
    ///
    /// # Errors
    ///
    /// A price the money library refuses, an author with a non-integer key, a slug error or a
    /// database error.
    pub async fn execute(
        &self,
        advertisement: &Advertisement,
        data: AdvertisementData,
    ) -> Result<Advertisement, AdvertisementsError> {
        let locale = locale();
        let mut saved = advertisement.clone();

        let mut name = saved.name.clone();
        name.set(locale.clone(), Some(data.name.clone()));
        let mut price_minor = saved.price_minor.clone();
        let mut currency = saved.currency.clone();
        if let Some(price) = data.price.clone() {
            match price {
                Some(price) => {
                    let (amount, code) = MoneyColumns::write("price", &price)?;
                    price_minor = Some(amount);
                    currency = Some(code);
                }
                None => price_minor = None,
            }
        }
        let mut category_id = saved.category_id;
        if let Some(category) = data.category.clone() {
            category_id = match category {
                Some(category) => resolvers::category_key(&category).await?,
                None => None,
            };
        }
        let mut description = saved.description.clone();
        if let Some(given) = data.description.clone() {
            description = given.map(|text| {
                let mut map = saved.description.clone().unwrap_or_default();
                map.set(locale.clone(), Some(text));
                map
            });
        }
        let meta = data.meta.clone().unwrap_or_else(|| saved.meta.clone());
        let published_at = data.published_at.unwrap_or(saved.published_at).map(second);
        let expires_at = data.expires_at.unwrap_or(saved.expires_at).map(second);
        let status = status_at(saved.status, published_at, expires_at, now());
        let (mut author_type, mut author_id) = (saved.author_type.clone(), saved.author_id);
        if let Some(author) = data.author.clone() {
            (author_type, author_id) = match author {
                Some(author) => {
                    let (kind, id) = author_columns(&author)?;
                    (Some(kind), Some(id))
                }
                None => (None, None),
            };
        }

        update!(saved {
            name,
            price_minor,
            currency,
            category_id,
            description,
            meta,
            published_at,
            expires_at,
            status,
            author_type,
            author_id,
        })
        .await?;
        AdvertisementUpdated {
            advertisement: saved.clone(),
        }
        .dispatch()
        .await?;
        Ok(saved)
    }
}
