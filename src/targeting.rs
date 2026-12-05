//! Geo targeting rules (the PHP `Targeting` value object and its cast).

use geolocation_for_rust_laravel::{Coordinates, Location};
use laravel::db;
use serde::de::{Deserialize, Deserializer};
use serde::ser::{Serialize, Serializer};
use serde_json::{Map, Value, json};

/// Who an ad is served to, as far as targeting knows: a resolved location, bare coordinates, a
/// country code, or an IP address still to resolve (see
/// [`AdvertisementsApi::targeted_in`](crate::AdvertisementsApi::targeted_in)).
#[derive(Debug, Clone, PartialEq)]
pub enum Viewer {
    /// A resolved location (its country and, unless it sits at 0,0, its coordinates).
    Location(Location),
    /// Coordinates only: country rules can't be decided for it.
    Coordinates(Coordinates),
    /// An ISO country code only (trimmed and upper-cased): radius rules can't be decided for it.
    Country(String),
    /// An IP address, located through geolocation before targeting reads it.
    Ip(String),
}

impl Viewer {
    /// The viewer a request comes from: its client IP (the PHP twin's implicit `request()`).
    #[must_use]
    pub fn from_request(request: &laravel::http::Request) -> Self {
        Self::Ip(request.ip().to_string())
    }

    /// The viewer's country, upper-cased; none when it is blank or unknown.
    #[must_use]
    pub fn country(&self) -> Option<String> {
        let country = match self {
            Self::Location(location) => location.country_iso_code.as_str(),
            Self::Country(code) => code.as_str(),
            Self::Coordinates(_) | Self::Ip(_) => "",
        };
        let country = php_trim(country).to_uppercase();
        (!country.is_empty()).then_some(country)
    }

    /// The viewer's coordinates; none for a location at 0,0 (the providers' "unknown").
    #[must_use]
    pub fn coordinates(&self) -> Option<Coordinates> {
        match self {
            Self::Coordinates(coordinates) => Some(*coordinates),
            Self::Location(location) if !(location.latitude == 0.0 && location.longitude == 0.0) => {
                location.coordinates().ok()
            }
            _ => None,
        }
    }
}

impl From<&laravel::http::Request> for Viewer {
    fn from(request: &laravel::http::Request) -> Self {
        Self::from_request(request)
    }
}

impl From<Location> for Viewer {
    fn from(location: Location) -> Self {
        Self::Location(location)
    }
}

impl From<Coordinates> for Viewer {
    fn from(coordinates: Coordinates) -> Self {
        Self::Coordinates(coordinates)
    }
}

/// How targeting treats untargeted ads and viewers it can't place (the
/// `ADVERTISEMENTS_GEO_UNTARGETED_MATCH` and `ADVERTISEMENTS_GEO_MATCH_WHEN_UNKNOWN` settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetingPolicy {
    /// Untargeted ads match a placed viewer too.
    pub untargeted_match: bool,
    /// A viewer targeting can't place sees every ad, and a rule the viewer lacks the fact for
    /// passes (`match_when_unknown = all`).
    pub unknown_matches: bool,
}

impl Default for TargetingPolicy {
    /// The defaults: untargeted ads match, unknown viewers see untargeted ads only.
    fn default() -> Self {
        Self {
            untargeted_match: true,
            unknown_matches: false,
        }
    }
}

impl TargetingPolicy {
    /// The policy the settings give.
    ///
    /// # Errors
    ///
    /// An unknown `ADVERTISEMENTS_GEO_MATCH_WHEN_UNKNOWN`.
    pub fn from_config(
        config: &crate::AdvertisementsConfig,
    ) -> Result<Self, package_toolkit_for_rust_laravel::config::ConfigError> {
        Ok(Self {
            untargeted_match: config.untargeted_match,
            unknown_matches: config.unknown_viewers_see_all()?,
        })
    }
}

/// An ad's targeting rules: include / exclude countries and a radius around a center. No rules
/// at all is no targeting, stored as `NULL` (the ad is untargeted).
#[derive(Debug, Clone, Default, PartialEq, db::Json)]
pub struct Targeting {
    /// Countries the ad runs in (upper-case ISO codes); empty: every country.
    pub countries: Vec<String>,
    /// Countries the ad never runs in.
    pub exclude_countries: Vec<String>,
    /// The center of the radius rule.
    pub center: Option<Coordinates>,
    /// The radius around the center, in kilometres.
    pub radius_km: Option<f64>,
}

impl Targeting {
    /// Targeting to the given countries, kept as given like the PHP constructor (matching ignores
    /// case; [`from_value`](Self::from_value) normalises).
    #[must_use]
    pub fn countries<S: Into<String>>(countries: impl IntoIterator<Item = S>) -> Self {
        Self {
            countries: countries.into_iter().map(Into::into).collect(),
            ..Self::default()
        }
    }

    /// The rules with `countries` excluded (kept as given).
    #[must_use]
    pub fn excluding<S: Into<String>>(mut self, countries: impl IntoIterator<Item = S>) -> Self {
        self.exclude_countries = countries.into_iter().map(Into::into).collect();
        self
    }

    /// The rules with a radius of `radius_km` around `center`.
    #[must_use]
    pub fn within(mut self, center: Coordinates, radius_km: f64) -> Self {
        self.center = Some(center);
        self.radius_km = Some(radius_km);
        self
    }

    /// The rules a stored or submitted JSON value holds, read leniently as the PHP `fromArray`:
    /// codes upper-cased and de-duplicated (non-strings and blanks dropped), a center only with
    /// two numeric coordinates, a radius only when numeric (PHP's `is_numeric`, so `" 52.52"`
    /// and `"1e2"` count).
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        let field = |key: &str| value.as_object().and_then(|object| object.get(key));
        Self {
            countries: codes(field("countries")),
            exclude_countries: codes(field("exclude_countries")),
            center: field("center").and_then(center_from),
            radius_km: field("radius_km").and_then(php_numeric),
        }
    }

    /// Whether there are no rules: no countries either way and no complete radius.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.countries.is_empty() && self.exclude_countries.is_empty() && !self.has_radius()
    }

    fn has_radius(&self) -> bool {
        self.center.is_some() && self.radius_km.is_some()
    }

    /// Whether `viewer` passes the rules. A rule the viewer lacks the fact for (a country list
    /// for a viewer known only by coordinates, a radius for one known only by country) passes
    /// with `unknown_matches` and fails without it.
    #[must_use]
    pub fn matches(&self, viewer: &Viewer, unknown_matches: bool) -> bool {
        self.country_rules_met(viewer.country().as_deref(), unknown_matches)
            && self.radius_rule_met(viewer.coordinates().as_ref(), unknown_matches)
    }

    /// Whether targeting can place `viewer` at all (a country or coordinates).
    #[must_use]
    pub fn can_place(viewer: Option<&Viewer>) -> bool {
        viewer.is_some_and(|viewer| viewer.country().is_some() || viewer.coordinates().is_some())
    }

    fn country_rules_met(&self, country: Option<&str>, unknown_matches: bool) -> bool {
        if self.countries.is_empty() && self.exclude_countries.is_empty() {
            return true;
        }
        let Some(country) = country else {
            return unknown_matches;
        };
        if self.exclude_countries.iter().any(|code| code.to_uppercase() == country) {
            return false;
        }
        self.countries.is_empty() || self.countries.iter().any(|code| code.to_uppercase() == country)
    }

    fn radius_rule_met(&self, coordinates: Option<&Coordinates>, unknown_matches: bool) -> bool {
        let (Some(center), Some(radius)) = (&self.center, self.radius_km) else {
            return true;
        };
        match coordinates {
            Some(coordinates) => center.near(coordinates, radius),
            None => unknown_matches,
        }
    }

    /// The rules as the PHP twin's `toArray()`: whole numbers without a fraction, as PHP's
    /// `json_encode` writes floats.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "countries": self.countries,
            "exclude_countries": self.exclude_countries,
            "center": self.center.as_ref().map(|center| json!({
                "latitude": php_float(center.latitude()),
                "longitude": php_float(center.longitude()),
            })),
            "radius_km": self.radius_km.map(php_float),
        })
    }
}

impl Serialize for Targeting {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_value().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Targeting {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::from_value(&Value::deserialize(deserializer)?))
    }
}

/// A float as PHP's `json_encode` writes it: a whole value as an integer.
pub(crate) fn php_float(value: f64) -> Value {
    #[allow(clippy::cast_possible_truncation)] // checked: whole and well within i64
    if value.fract() == 0.0 && value.abs() < 1e15 {
        return Value::from(value as i64);
    }
    Value::from(value)
}

fn normalize(codes: impl Iterator<Item = String>) -> Vec<String> {
    let mut clean: Vec<String> = Vec::new();
    for code in codes {
        if code.is_empty() {
            continue;
        }
        let code = code.to_uppercase();
        if !clean.contains(&code) {
            clean.push(code);
        }
    }
    clean
}

fn codes(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => normalize(items.iter().filter_map(|item| item.as_str().map(str::to_owned))),
        Some(Value::Object(items)) => normalize(items.values().filter_map(|item| item.as_str().map(str::to_owned))),
        _ => Vec::new(),
    }
}

fn center_from(value: &Value) -> Option<Coordinates> {
    let object: &Map<String, Value> = value.as_object()?;
    let latitude = object.get("latitude").and_then(php_numeric)?;
    let longitude = object.get("longitude").and_then(php_numeric)?;
    Coordinates::new(latitude, longitude).ok()
}

/// PHP's `is_numeric` + `(float)`: a number, or a numeric string (surrounding whitespace allowed,
/// a sign, decimals and an exponent; no hex).
pub(crate) fn php_numeric(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => {
            let text = text.trim_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C']);
            let body = text.strip_prefix(['+', '-']).unwrap_or(text);
            let (mantissa, exponent) = match body.find(['e', 'E']) {
                Some(at) => (&body[..at], Some(&body[at + 1..])),
                None => (body, None),
            };
            let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
            let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
            let mantissa_ok = digits(whole) && digits(fraction) && !(whole.is_empty() && fraction.is_empty());
            let exponent_ok = exponent.is_none_or(|exponent| {
                let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
                !exponent.is_empty() && digits(exponent)
            });
            if mantissa_ok && exponent_ok {
                text.parse::<f64>().ok()
            } else {
                None
            }
        }
        _ => None,
    }
}

fn php_trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn php_numeric_strings() {
        for (text, expected) in [
            (" 52.52", Some(52.52)),
            ("13.405 ", Some(13.405)),
            ("1e2", Some(100.0)),
            (".5", Some(0.5)),
            ("5.", Some(5.0)),
            ("-3", Some(-3.0)),
            ("north", None),
            ("", None),
            (".", None),
            ("1e", None),
            ("0x1A", None),
        ] {
            assert_eq!(php_numeric(&Value::from(text)), expected, "{text}");
        }
        assert_eq!(php_numeric(&Value::Bool(true)), None);
    }

    #[test]
    fn builders_normalise() {
        let rules = Targeting::countries(["sk"]).excluding(["cz"]);
        assert_eq!(rules.countries, vec!["sk"]);
        assert_eq!(rules.exclude_countries, vec!["cz"]);
        assert!(rules.matches(&Viewer::Country("SK".to_owned()), false));
        assert!(!rules.matches(&Viewer::Country("CZ".to_owned()), false));
        assert!(!rules.is_empty());
        assert_eq!(php_float(1.5), Value::from(1.5));
    }
}
