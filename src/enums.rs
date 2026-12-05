//! The package's closed sets, with the PHP twin's values.

use enums_for_rust_laravel::Helpers;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

/// Where an advertisement is in its lifecycle. The `status` column holds the status the dates
/// gave when the ad was last written; [`Advertisement::effective_status`](crate::Advertisement::effective_status)
/// reads it from the dates now (the PHP accessor).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize, Enum, Helpers)]
#[serde(rename_all = "snake_case")]
pub enum AdvertisementStatus {
    /// Not published.
    #[default]
    Draft,
    /// Published from a future moment.
    Scheduled,
    /// Live (unless it has expired since).
    Published,
    /// Past its expiry.
    Expired,
    /// Taken down for good; the dates no longer move it.
    Archived,
}

impl AdvertisementStatus {
    /// The stored value (`draft`, `scheduled`, `published`, `expired`, `archived`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Scheduled => "scheduled",
            Self::Published => "published",
            Self::Expired => "expired",
            Self::Archived => "archived",
        }
    }
}

impl std::fmt::Display for AdvertisementStatus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// What a tracking row records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum, Helpers)]
#[serde(rename_all = "snake_case")]
pub enum AdvertisementEventType {
    /// The ad was shown.
    Impression,
    /// The ad was clicked.
    Click,
}

impl AdvertisementEventType {
    /// The stored value (`impression`, `click`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Impression => "impression",
            Self::Click => "click",
        }
    }

    /// The advertisement's counter column the type increments.
    #[must_use]
    pub const fn counter_column(self) -> &'static str {
        match self {
            Self::Impression => "impressions_count",
            Self::Click => "clicks_count",
        }
    }
}

impl std::fmt::Display for AdvertisementEventType {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}
