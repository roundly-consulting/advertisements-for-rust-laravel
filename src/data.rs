//! The package's input and value types (the PHP DTOs).

use std::fmt;

use laravel::db;
use laravel::time::Timestamp;
use money_for_rust_laravel::{Amount, IntoCurrency, Minor, Money};
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{Serialize, SerializeMap, SerializeSeq, Serializer};
use serde_json::{Map, Value};

use crate::config::AdvertisementsConfig;
use crate::error::AdvertisementsError;
use crate::models::{Category, Placement};

/// A JSON object kept in its insertion order (the PHP `collection` cast on `meta`). An empty one
/// is stored as `[]`, as PHP encodes an empty collection.
#[derive(Clone, Debug, Default, PartialEq, db::Json)]
pub struct Meta(pub Map<String, Value>);

impl Meta {
    /// Meta from `(key, value)` pairs, in order.
    pub fn from_pairs<K: Into<String>, V: Into<Value>>(pairs: impl IntoIterator<Item = (K, V)>) -> Self {
        Self(
            pairs
                .into_iter()
                .map(|(key, value)| (key.into(), value.into()))
                .collect(),
        )
    }

    /// The value under `key`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    /// Whether there are no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Sets `key`, in place when it is there, else at the end (a PHP array merge).
    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<Value>) {
        self.0.insert(key.into(), value.into());
    }
}

impl Serialize for Meta {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.is_empty() {
            return serializer.serialize_seq(Some(0)).and_then(SerializeSeq::end);
        }
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (key, value) in &self.0 {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Meta {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MetaVisitor;

        impl<'de> Visitor<'de> for MetaVisitor {
            type Value = Meta;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object or array")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Meta, A::Error> {
                let mut map = Map::new();
                while let Some((key, value)) = access.next_entry::<String, Value>()? {
                    map.insert(key, value);
                }
                Ok(Meta(map))
            }

            // A PHP list: its keys are its indexes.
            fn visit_seq<A: SeqAccess<'de>>(self, mut access: A) -> Result<Meta, A::Error> {
                let mut map = Map::new();
                let mut index = 0_usize;
                while let Some(value) = access.next_element::<Value>()? {
                    map.insert(index.to_string(), value);
                    index += 1;
                }
                Ok(Meta(map))
            }
        }

        deserializer.deserialize_any(MetaVisitor)
    }
}

/// A placement as the API takes it: the model, its id, or a slug (a digit-only string of up to 18
/// digits that names no slug is tried as an id, as the PHP resolver does).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PlacementRef {
    /// A loaded placement (its id and slug).
    Model {
        /// The id.
        id: i64,
        /// The slug.
        slug: String,
    },
    /// An id.
    Id(i64),
    /// A slug, or a digit-only id.
    Key(String),
}

impl From<&Placement> for PlacementRef {
    fn from(placement: &Placement) -> Self {
        Self::Model {
            id: placement.id,
            slug: placement.slug.clone(),
        }
    }
}

impl From<i64> for PlacementRef {
    fn from(id: i64) -> Self {
        Self::Id(id)
    }
}

impl From<&str> for PlacementRef {
    fn from(key: &str) -> Self {
        Self::Key(key.to_owned())
    }
}

impl From<String> for PlacementRef {
    fn from(key: String) -> Self {
        Self::Key(key)
    }
}

impl From<&String> for PlacementRef {
    fn from(key: &String) -> Self {
        Self::Key(key.clone())
    }
}

impl From<&Self> for PlacementRef {
    fn from(reference: &Self) -> Self {
        reference.clone()
    }
}

impl fmt::Display for PlacementRef {
    /// The reference as the PHP twin's messages print it: a model's slug, an id, or the key.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Model { slug, .. } => formatter.write_str(slug),
            Self::Id(id) => write!(formatter, "{id}"),
            Self::Key(key) => formatter.write_str(key),
        }
    }
}

/// A category as the API takes it: the model, its id, or a slug (digit-only strings as for
/// [`PlacementRef`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CategoryRef {
    /// A loaded category's id.
    Model(i64),
    /// An id.
    Id(i64),
    /// A slug, or a digit-only id.
    Key(String),
}

impl From<&Category> for CategoryRef {
    fn from(category: &Category) -> Self {
        Self::Model(category.id)
    }
}

impl From<i64> for CategoryRef {
    fn from(id: i64) -> Self {
        Self::Id(id)
    }
}

impl From<&str> for CategoryRef {
    fn from(key: &str) -> Self {
        Self::Key(key.to_owned())
    }
}

impl From<String> for CategoryRef {
    fn from(key: String) -> Self {
        Self::Key(key)
    }
}

/// What a create or an update writes (the PHP `AdvertisementData`). Only the name is always
/// written; every other field is written only when it was given, so an update can leave it alone
/// (given as nothing, it is cleared):
///
/// ```
/// use advertisements_for_rust_laravel::data::AdvertisementData;
///
/// let data = AdvertisementData::new("Summer Sale").description("Hot deals").without_price();
/// assert!(data.provides("price"));
/// assert!(!data.provides("category"));
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AdvertisementData {
    /// The name, in the current locale.
    pub name: String,
    /// The price (`Some(None)`: given as none).
    pub price: Option<Option<Money>>,
    /// The category.
    pub category: Option<Option<CategoryRef>>,
    /// The description, in the current locale (given as none: the whole column is cleared).
    pub description: Option<Option<String>>,
    /// The author (a host model).
    pub author: Option<Option<ModelRef>>,
    /// Free-form meta.
    pub meta: Option<Option<Meta>>,
    /// When it goes (or went) live.
    pub published_at: Option<Option<Timestamp>>,
    /// When it expires.
    pub expires_at: Option<Option<Timestamp>>,
}

impl AdvertisementData {
    /// Data with only a name.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Data priced at `minor` units of `currency` (`None`: `ADVERTISEMENTS_CURRENCY`).
    ///
    /// # Errors
    ///
    /// When the amount or the currency is invalid.
    pub fn from_minor(
        name: impl Into<String>,
        minor: impl Into<Minor>,
        currency: Option<&str>,
    ) -> Result<Self, AdvertisementsError> {
        let currency = currency.map_or_else(|| AdvertisementsConfig::current().default_currency(), str::to_owned);
        Ok(Self::new(name).price(Money::of_minor(minor, currency.as_str())?))
    }

    /// Data priced at `amount` (a decimal in major units) of `currency` (`None`:
    /// `ADVERTISEMENTS_CURRENCY`).
    ///
    /// # Errors
    ///
    /// When the amount or the currency is invalid (more decimals than the currency has, too).
    pub fn from_decimal(
        name: impl Into<String>,
        amount: impl Into<Amount>,
        currency: Option<&str>,
    ) -> Result<Self, AdvertisementsError> {
        let currency = currency.map_or_else(|| AdvertisementsConfig::current().default_currency(), str::to_owned);
        Ok(Self::new(name).price(Money::of_major(amount, currency.as_str())?))
    }

    /// The data priced in `currency` (any registered code, or a money `Currency`).
    ///
    /// # Errors
    ///
    /// When the currency isn't registered.
    pub fn priced(self, minor: impl Into<Minor>, currency: impl IntoCurrency) -> Result<Self, AdvertisementsError> {
        Ok(self.price(Money::of_minor(minor, currency)?))
    }

    /// Sets the price.
    #[must_use]
    pub fn price(mut self, price: Money) -> Self {
        self.price = Some(Some(price));
        self
    }

    /// Clears the price.
    #[must_use]
    pub fn without_price(mut self) -> Self {
        self.price = Some(None);
        self
    }

    /// Sets the category.
    #[must_use]
    pub fn category(mut self, category: impl Into<CategoryRef>) -> Self {
        self.category = Some(Some(category.into()));
        self
    }

    /// Clears the category.
    #[must_use]
    pub fn without_category(mut self) -> Self {
        self.category = Some(None);
        self
    }

    /// Sets the description in the current locale.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(Some(description.into()));
        self
    }

    /// Clears the description (every locale).
    #[must_use]
    pub fn without_description(mut self) -> Self {
        self.description = Some(None);
        self
    }

    /// Sets the author.
    #[must_use]
    pub fn author(mut self, author: ModelRef) -> Self {
        self.author = Some(Some(author));
        self
    }

    /// Clears the author.
    #[must_use]
    pub fn without_author(mut self) -> Self {
        self.author = Some(None);
        self
    }

    /// Sets the meta.
    #[must_use]
    pub fn meta(mut self, meta: Meta) -> Self {
        self.meta = Some(Some(meta));
        self
    }

    /// Clears the meta.
    #[must_use]
    pub fn without_meta(mut self) -> Self {
        self.meta = Some(None);
        self
    }

    /// Sets the publish moment.
    #[must_use]
    pub fn published_at(mut self, at: Timestamp) -> Self {
        self.published_at = Some(Some(at));
        self
    }

    /// Clears the publish moment.
    #[must_use]
    pub fn without_published_at(mut self) -> Self {
        self.published_at = Some(None);
        self
    }

    /// Sets the expiry.
    #[must_use]
    pub fn expires_at(mut self, at: Timestamp) -> Self {
        self.expires_at = Some(Some(at));
        self
    }

    /// Clears the expiry.
    #[must_use]
    pub fn without_expires_at(mut self) -> Self {
        self.expires_at = Some(None);
        self
    }

    /// Whether the data gives `field` (`name`, `price`, `category`, `description`, `author`,
    /// `meta`, `published_at`, `expires_at`; the name always).
    #[must_use]
    pub fn provides(&self, field: &str) -> bool {
        match field {
            "name" => true,
            "price" => self.price.is_some(),
            "category" => self.category.is_some(),
            "description" => self.description.is_some(),
            "author" => self.author.is_some(),
            "meta" => self.meta.is_some(),
            "published_at" | "publishedAt" => self.published_at.is_some(),
            "expires_at" | "expiresAt" => self.expires_at.is_some(),
            _ => false,
        }
    }
}

/// What a tracking call knows about the viewer (the PHP `ImpressionData`). It travels into the
/// buffered tracking job, so it holds plain values only.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ImpressionData {
    /// The viewer's IP: stored in the meta and, with geo stamping on, located.
    pub ip: Option<String>,
    /// The viewer's user agent.
    pub user_agent: Option<String>,
    /// The referring page.
    pub referrer: Option<String>,
    /// When it happened (default: now).
    pub occurred_at: Option<Timestamp>,
    /// Extra meta, merged over the context keys.
    pub meta: Option<Meta>,
}

impl ImpressionData {
    /// Empty data.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The data a request gives: its client IP, user agent and referrer.
    #[must_use]
    pub fn from_request(request: &laravel::http::Request) -> Self {
        let header = |name: &str| request.header(name).map(str::to_owned);
        Self {
            ip: Some(request.ip().to_string()),
            user_agent: header("user-agent"),
            referrer: header("referer"),
            ..Self::default()
        }
    }

    /// With the viewer's IP.
    #[must_use]
    pub fn ip(mut self, ip: impl Into<String>) -> Self {
        self.ip = Some(ip.into());
        self
    }

    /// With the user agent.
    #[must_use]
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = Some(user_agent.into());
        self
    }

    /// With the referrer.
    #[must_use]
    pub fn referrer(mut self, referrer: impl Into<String>) -> Self {
        self.referrer = Some(referrer.into());
        self
    }

    /// With the moment it happened.
    #[must_use]
    pub fn occurred_at(mut self, at: Timestamp) -> Self {
        self.occurred_at = Some(at);
        self
    }

    /// With extra meta.
    #[must_use]
    pub fn meta(mut self, meta: Meta) -> Self {
        self.meta = Some(meta);
        self
    }

    /// The meta a tracking row stores: `ip`, `user_agent`, `referrer` (when given), then the extra
    /// meta over them (the PHP `toMeta`).
    #[must_use]
    pub fn to_meta(&self) -> Meta {
        let mut meta = Meta::default();
        for (key, value) in [
            ("ip", &self.ip),
            ("user_agent", &self.user_agent),
            ("referrer", &self.referrer),
        ] {
            if let Some(value) = value {
                meta.insert(key, value.clone());
            }
        }
        if let Some(custom) = &self.meta {
            for (key, value) in &custom.0 {
                meta.insert(key.clone(), value.clone());
            }
        }
        meta
    }
}
