use laravel::db::{Condition, col};
use laravel::model::{Changes, Draft, Faker, Hooks, IntoCreate, create, factory, model, update};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::database::SoftDeletable;
use sluggable_for_rust_laravel::{ManualSlugPolicy, SlugDefinition, SlugOptions, Sluggable};

use crate::config::AdvertisementsConfig;
use crate::data::Meta;
use crate::error::AdvertisementsError;
use crate::models::now;
use crate::translations::Translations;

/// An advertisement category, in a tree (`parent_id`), with a translatable name and an immutable
/// string slug (generated from the name in the fallback locale, or given; a taken slug given by
/// hand is refused). Soft-deleted like the PHP twin's: filter [`Category::kept`].
#[model(table = "categories", morph = "advertisement_category", hooks)]
pub struct Category {
    /// The key.
    pub id: i64,
    /// The slug.
    #[default]
    pub slug: String,
    /// The name per locale.
    pub name: Translations,
    /// The parent category.
    pub parent_id: Option<i64>,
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
impl SoftDeletable for Category {
    const DELETED_AT: Option<&'static str> = Some("deleted_at");
}

impl Sluggable for Category {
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

impl Hooks for Category {
    async fn creating(draft: &mut Draft<Self>) -> laravel::Result<()> {
        sluggable_for_rust_laravel::creating(draft).await
    }

    async fn updating(&mut self, changes: &Changes<Self>) -> laravel::Result<()> {
        sluggable_for_rust_laravel::updating(self, changes).await
    }
}

impl Category {
    /// Rows that aren't soft-deleted.
    #[must_use]
    pub fn kept() -> Condition {
        col("categories.deleted_at").is_null()
    }

    /// Soft-deleted rows only.
    #[must_use]
    pub fn only_trashed() -> Condition {
        col("categories.deleted_at").is_not_null()
    }

    /// The name in the current locale (with the configured fallback).
    #[must_use]
    pub fn localized_name(&self) -> Option<String> {
        let fallback = AdvertisementsConfig::current().optional_fallback_locale();
        self.name
            .translate(&super::locale(), fallback.as_deref())
            .map(str::to_owned)
    }

    /// The parent category (a kept one).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn parent(&self) -> Result<Option<Self>, AdvertisementsError> {
        match self.parent_id {
            Some(parent) => Ok(Self::query().filter(Self::id.eq(parent) & Self::kept()).first().await?),
            None => Ok(None),
        }
    }

    /// The direct children (kept ones), by id.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn children(&self) -> Result<Vec<Self>, AdvertisementsError> {
        Ok(Self::query()
            .filter(Self::parent_id.eq(Some(self.id)) & Self::kept())
            .order_by(Self::id.asc())
            .get()
            .await?)
    }

    /// Every descendant, depth first (the PHP `descendants()`), a cycle visited once.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn descendants(&self) -> Result<Vec<Self>, AdvertisementsError> {
        let mut found: Vec<Self> = Vec::new();
        let mut stack: Vec<Self> = self.children().await?.into_iter().rev().collect();
        while let Some(category) = stack.pop() {
            if category.id == self.id || found.iter().any(|seen| seen.id == category.id) {
                continue;
            }
            let children = category.children().await?;
            found.push(category);
            stack.extend(children.into_iter().rev());
        }
        Ok(found)
    }

    /// Its kept advertisements, by id (the PHP `advertisements` relation).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn advertisements(&self) -> Result<Vec<super::Advertisement>, AdvertisementsError> {
        use super::Advertisement;
        Ok(Advertisement::query()
            .filter(Advertisement::category_id.eq(Some(self.id)) & Advertisement::kept())
            .order_by(Advertisement::id.asc())
            .get()
            .await?)
    }

    /// Soft-deletes the category (its ads keep pointing at it, as in PHP).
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

    /// Restores a soft-deleted category.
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

/// Builds categories: a title-cased word with a unique slug.
#[factory(Category)]
pub struct CategoryFactory;

impl CategoryFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Category> {
        let word = fake.word();
        let slug = format!("{}-{}", word.to_lowercase(), fake.number(1..=100_000));
        let name = Translations::single("en", title(&word));
        create!(Category { slug, name })
    }
}

pub(crate) fn title(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}
