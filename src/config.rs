//! The package settings (`ADVERTISEMENTS_*`).

// One flag per PHP setting: the twin's config keys, not a state machine.
#![allow(clippy::struct_excessive_bools)]

use laravel::config::{Env, Section};
use laravel::context::Context;
use package_toolkit_for_rust_laravel::config::{ConfigError, ensure_one_of};

use crate::keys;

/// `ADVERTISEMENTS_GEO_MATCH_WHEN_UNKNOWN`: an unplaceable viewer sees untargeted ads only.
pub const UNKNOWN_UNTARGETED_ONLY: &str = "untargeted_only";
/// `ADVERTISEMENTS_GEO_MATCH_WHEN_UNKNOWN`: an unplaceable viewer sees every active ad.
pub const UNKNOWN_ALL: &str = "all";

/// The package's settings, read from the environment (the PHP twin's
/// `config/advertisements.php`).
///
/// Settings the PHP twin keeps in the config file without an env variable read
/// `ADVERTISEMENTS_<KEY>` here; hosts may also change them in code with
/// `config.section_mut::<AdvertisementsConfig>()`. A blank value is not set, so the default
/// applies. Every value is checked when the application boots.
#[derive(Clone, Debug, Section)]
pub struct AdvertisementsConfig {
    /// Run the package migrations (`ADVERTISEMENTS_RUN_MIGRATIONS`); off when the host owns the
    /// tables.
    #[env("ADVERTISEMENTS_RUN_MIGRATIONS", default = true)]
    pub run_migrations: bool,

    /// The key type of the author columns (`ADVERTISEMENTS_KEY_TYPE`): `bigint`, or `uuid` / `ulid`
    /// with the matching `uuid-keys` / `ulid-keys` feature (a model's field types follow the build).
    #[env("ADVERTISEMENTS_KEY_TYPE", default = "bigint")]
    pub key_type: String,

    /// Record impressions and clicks on the queue instead of inline
    /// (`ADVERTISEMENTS_TRACKING_BUFFERED`).
    #[env("ADVERTISEMENTS_TRACKING_BUFFERED", default = false)]
    pub tracking_buffered: bool,

    /// The queue buffered tracking goes to (`ADVERTISEMENTS_TRACKING_QUEUE`; blank: the default).
    #[env("ADVERTISEMENTS_TRACKING_QUEUE")]
    pub tracking_queue: Option<String>,

    /// The queue connection buffered tracking goes to (`ADVERTISEMENTS_TRACKING_CONNECTION`).
    #[env("ADVERTISEMENTS_TRACKING_CONNECTION")]
    pub tracking_connection: Option<String>,

    /// The locale a translation falls back to (`ADVERTISEMENTS_FALLBACK_LOCALE`). Unset: the
    /// application's fallback locale; blank: no fallback (and slugs use `en`).
    #[env("ADVERTISEMENTS_FALLBACK_LOCALE")]
    pub fallback_locale: Option<String>,

    /// Keep retired advertisement slugs and redirect them (`ADVERTISEMENTS_SLUG_HISTORY`); needs
    /// sluggable's history table.
    #[env("ADVERTISEMENTS_SLUG_HISTORY", default = false)]
    pub slug_history: bool,

    /// The currency of `AdvertisementData::from_minor`/`from_decimal` without one
    /// (`ADVERTISEMENTS_CURRENCY`).
    #[env("ADVERTISEMENTS_CURRENCY", default = "EUR")]
    pub currency: String,

    /// The per-placement creative bucket prefix (`ADVERTISEMENTS_MEDIA_CREATIVE_BUCKET_PREFIX`):
    /// buckets are `{prefix}:{placement-slug}`.
    #[env("ADVERTISEMENTS_MEDIA_CREATIVE_BUCKET_PREFIX", default = "creative")]
    pub creative_bucket_prefix: String,

    /// The size-less creative bucket tried before a text ad (`ADVERTISEMENTS_MEDIA_FALLBACK_BUCKET`).
    #[env("ADVERTISEMENTS_MEDIA_FALLBACK_BUCKET", default = "creative")]
    pub fallback_bucket: String,

    /// The disk creatives are stored on (`ADVERTISEMENTS_MEDIA_DISK`; blank: the media default).
    #[env("ADVERTISEMENTS_MEDIA_DISK")]
    pub media_disk: Option<String>,

    /// Responsive widths for creatives (`ADVERTISEMENTS_MEDIA_RESPONSIVE_WIDTHS`, a comma list of
    /// whole numbers ≥ 1; blank: the media default).
    #[env("ADVERTISEMENTS_MEDIA_RESPONSIVE_WIDTHS")]
    pub responsive_widths: Option<String>,

    /// The creative variant rendered (`ADVERTISEMENTS_MEDIA_DISPLAY_VARIANT`).
    #[env("ADVERTISEMENTS_MEDIA_DISPLAY_VARIANT", default = "display")]
    pub display_variant: String,

    /// Try the fallback bucket when a placement has no creative
    /// (`ADVERTISEMENTS_MEDIA_USE_FALLBACK_BUCKET`).
    #[env("ADVERTISEMENTS_MEDIA_USE_FALLBACK_BUCKET", default = true)]
    pub use_fallback_bucket: bool,

    /// The view a text ad renders (`ADVERTISEMENTS_MEDIA_TEXT_AD_VIEW`).
    #[env("ADVERTISEMENTS_MEDIA_TEXT_AD_VIEW", default = "advertisements::text-ad")]
    pub text_ad_view: String,

    /// Filter served ads by the viewer's location (`ADVERTISEMENTS_GEO_TARGETING`).
    #[env("ADVERTISEMENTS_GEO_TARGETING", default = true)]
    pub geo_targeting: bool,

    /// Untargeted ads match a placed viewer too (`ADVERTISEMENTS_GEO_UNTARGETED_MATCH`).
    #[env("ADVERTISEMENTS_GEO_UNTARGETED_MATCH", default = true)]
    pub untargeted_match: bool,

    /// What an unplaceable viewer sees, and how a rule the viewer lacks the fact for is decided
    /// (`ADVERTISEMENTS_GEO_MATCH_WHEN_UNKNOWN`: `untargeted_only` or `all`).
    #[env("ADVERTISEMENTS_GEO_MATCH_WHEN_UNKNOWN", default = "untargeted_only")]
    pub match_when_unknown: String,

    /// Stamp tracking rows with the viewer's country and location (`ADVERTISEMENTS_GEO_STAMP`).
    #[env("ADVERTISEMENTS_GEO_STAMP", default = true)]
    pub stamp_events: bool,
}

/// The env variable of [`AdvertisementsConfig::fallback_locale`].
pub(crate) const FALLBACK_LOCALE: &str = "ADVERTISEMENTS_FALLBACK_LOCALE";

/// Whether `key` is set in `env` but blank (`""`, `null`, `empty`, …). Laravel Rust's `Env` reads
/// such a value as unset and has no presence check, so this looks the name up in the key list its
/// `Debug` prints (names only, never values).
pub(crate) fn env_is_blank(env: &Env, key: &str) -> bool {
    env.get::<String>(key).is_none() && format!("{env:?}").contains(&format!("{key:?}"))
}

fn blank(value: &str) -> bool {
    value.trim().is_empty()
}

fn or<'a>(value: &'a str, default: &'a str) -> &'a str {
    if blank(value) { default } else { value }
}

fn optional(value: Option<&String>) -> Option<String> {
    value.filter(|value| !blank(value)).cloned()
}

impl AdvertisementsConfig {
    /// The settings of the running application; the defaults outside one (a unit test, a raw
    /// Tokio task), never a panic.
    #[must_use]
    pub fn current() -> Self {
        Context::current()
            .and_then(|_| laravel::config().get::<Self>().cloned())
            .unwrap_or_default()
    }

    /// Checks every setting, as the PHP twin's strict readers do one by one.
    ///
    /// # Errors
    ///
    /// The first problem: a key type other than the one this build stores, an unknown `match_when_unknown`, or a
    /// junk responsive width.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let key_type = or(&self.key_type, "bigint").to_ascii_lowercase();
        ensure_one_of("advertisements.key_type", &key_type, &["bigint", "uuid", "ulid"])?;
        if key_type != keys::author_key_type() {
            return Err(ConfigError::invalid(
                "advertisements.key_type",
                &self.key_type,
                format!(
                    "expected {}, the type this build stores (enable the `uuid-keys` or `ulid-keys` feature for another)",
                    keys::author_key_type()
                ),
            ));
        }
        self.unknown_viewers_see_all()?;
        self.responsive_widths_list()?;
        Ok(())
    }

    /// Whether an unplaceable viewer sees every active ad (`match_when_unknown = all`).
    ///
    /// # Errors
    ///
    /// A value other than `untargeted_only` or `all`.
    pub fn unknown_viewers_see_all(&self) -> Result<bool, ConfigError> {
        let value = or(&self.match_when_unknown, UNKNOWN_UNTARGETED_ONLY);
        ensure_one_of(
            "advertisements.geo.match_when_unknown",
            value,
            &[UNKNOWN_UNTARGETED_ONLY, UNKNOWN_ALL],
        )?;
        Ok(value == UNKNOWN_ALL)
    }

    /// The creative responsive widths; none: the media library's default.
    ///
    /// # Errors
    ///
    /// A blank or non-integer entry, or one below 1.
    pub fn responsive_widths_list(&self) -> Result<Option<Vec<u32>>, ConfigError> {
        let Some(list) = optional(self.responsive_widths.as_ref()) else {
            return Ok(None);
        };
        let mut widths = Vec::new();
        for (index, entry) in list.split(',').enumerate() {
            let key = format!("advertisements.media.responsive_widths.{index}");
            let entry = entry.trim();
            let width = entry
                .parse::<u32>()
                .ok()
                .filter(|width| *width >= 1 && entry.bytes().all(|byte| byte.is_ascii_digit()))
                .ok_or_else(|| ConfigError::invalid(key, entry, "expected a whole number of at least 1"))?;
            widths.push(width);
        }
        Ok(Some(widths))
    }

    /// The locale a translation falls back to; none when blanked out.
    #[must_use]
    pub fn optional_fallback_locale(&self) -> Option<String> {
        if let Some(locale) = &self.fallback_locale {
            return optional(Some(locale));
        }
        let app = package_toolkit_for_rust_laravel::locale::config().fallback_locale;
        (!blank(&app)).then_some(app)
    }

    /// The fallback locale, `en` when none (the slug source locale).
    #[must_use]
    pub fn fallback_locale(&self) -> String {
        self.optional_fallback_locale().unwrap_or_else(|| "en".to_owned())
    }

    /// The default currency code.
    #[must_use]
    pub fn default_currency(&self) -> String {
        or(&self.currency, "EUR").to_owned()
    }

    /// The per-placement bucket prefix.
    #[must_use]
    pub fn creative_bucket_prefix(&self) -> &str {
        or(&self.creative_bucket_prefix, "creative")
    }

    /// The fallback creative bucket.
    #[must_use]
    pub fn fallback_bucket(&self) -> &str {
        or(&self.fallback_bucket, "creative")
    }

    /// The creative disk; none: the media library's.
    #[must_use]
    pub fn media_disk(&self) -> Option<String> {
        optional(self.media_disk.as_ref())
    }

    /// The creative variant rendered.
    #[must_use]
    pub fn display_variant(&self) -> &str {
        or(&self.display_variant, "display")
    }

    /// The text-ad view.
    #[must_use]
    pub fn text_ad_view(&self) -> &str {
        or(&self.text_ad_view, "advertisements::text-ad")
    }

    /// The buffered-tracking queue.
    #[must_use]
    pub fn tracking_queue(&self) -> Option<String> {
        optional(self.tracking_queue.as_ref())
    }

    /// The buffered-tracking connection.
    #[must_use]
    pub fn tracking_connection(&self) -> Option<String> {
        optional(self.tracking_connection.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_variable_is_told_apart_from_an_unset_one() {
        let env: Env = [("ADVERTISEMENTS_FALLBACK_LOCALE", ""), ("OTHER", "null")]
            .into_iter()
            .collect();
        assert!(env_is_blank(&env, FALLBACK_LOCALE));
        assert!(env_is_blank(&env, "OTHER"), "null counts as blank");
        let env: Env = [("X_ADVERTISEMENTS_FALLBACK_LOCALE", "")].into_iter().collect();
        assert!(!env_is_blank(&env, FALLBACK_LOCALE), "only the exact name");
        let env: Env = [("ADVERTISEMENTS_FALLBACK_LOCALE", "de")].into_iter().collect();
        assert!(!env_is_blank(&env, FALLBACK_LOCALE));
        assert!(!env_is_blank(&Env::default(), FALLBACK_LOCALE));
    }

    #[test]
    fn defaults_outside_an_application() {
        let config = AdvertisementsConfig::current();
        assert!(config.validate().is_ok());
        assert_eq!(config.default_currency(), "EUR");
        assert_eq!(config.creative_bucket_prefix(), "creative");
        assert_eq!(config.fallback_bucket(), "creative");
        assert_eq!(config.display_variant(), "display");
        assert_eq!(config.text_ad_view(), "advertisements::text-ad");
        assert_eq!(config.media_disk(), None);
        assert_eq!(config.tracking_queue(), None);
        assert_eq!(config.tracking_connection(), None);
        assert!(!config.unknown_viewers_see_all().unwrap());
    }

    #[test]
    fn strict_readers() {
        let mut config = AdvertisementsConfig::current();
        config.responsive_widths = Some("640, 320".to_owned());
        assert_eq!(config.responsive_widths_list().unwrap(), Some(vec![640, 320]));
        config.responsive_widths = Some("640,,1".to_owned());
        assert!(config.responsive_widths_list().is_err());
        config.responsive_widths = Some("0".to_owned());
        assert!(config.validate().is_err());
        config.responsive_widths = None;
        config.match_when_unknown = "everyone".to_owned();
        assert!(config.validate().is_err());
        config.match_when_unknown = "all".to_owned();
        assert!(config.unknown_viewers_see_all().unwrap());
        config.key_type = "uuid".to_owned();
        assert!(config.validate().is_err());
        config.key_type = String::new();
        config.fallback_locale = Some("  ".to_owned());
        assert_eq!(config.optional_fallback_locale(), None);
        assert_eq!(config.fallback_locale(), "en");
        config.fallback_locale = Some("sk".to_owned());
        assert_eq!(config.fallback_locale(), "sk");
        assert!(config.validate().is_ok());
    }
}
