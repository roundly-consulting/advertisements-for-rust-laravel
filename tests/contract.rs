//! The PHP twin's contract fixtures: the tables' schema, the targeting value object, the text-ad
//! markup and creative bucket names, and a fixed scenario's rows, events, statuses, scopes,
//! tracking, errors and pruning.

mod common;

use advertisements_for_rust_laravel::{
    Advertisement, AdvertisementData, AdvertisementEvent, AdvertisementEventType, AdvertisementPlacement,
    AdvertisementQuery, AdvertisementStatus, AdvertisementsApi, Category, CategoryRef, ImpressionData, Meta, Placement,
    PlacementRef, Targeting, TargetingPolicy, Translations, Viewer, advertisements,
};
use enums_for_rust_laravel::Helpers;
use geolocation_for_rust_laravel::{Coordinates, Location};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::{SignedDuration, Timestamp};
use money_for_rust_laravel::Money;
use package_toolkit_for_rust_laravel::locale;
use serde_json::{Map, Value, json};

use common::{location, r};

fn sqlite() -> laravel::Result<bool> {
    Ok(db::default_connection()?.driver() == db::Driver::Sqlite)
}

/// `cast(column as <type>)` for a text or float type; MySQL spells them `char` and `double`.
fn cast(column: &str, sql_type: &str) -> laravel::Result<String> {
    let mysql = matches!(
        db::default_connection()?.driver(),
        db::Driver::MySql | db::Driver::MariaDb
    );
    let sql_type = match (mysql, sql_type) {
        (true, "text") => "char",
        (true, "double precision") => "double",
        _ => sql_type,
    };
    Ok(format!("cast({column} as {sql_type})"))
}

/// Compares byte for byte on SQLite (where the PHP twin wrote the fixture), by content elsewhere:
/// PostgreSQL and MySQL reorder JSON keys.
fn assert_golden(name: &str, actual: &Value) -> laravel::Result<()> {
    if sqlite()? {
        testing_for_rust_laravel::goldens::assert_bytes_match(common::DIR, name, common::php_json(actual).as_bytes());
    } else {
        testing_for_rust_laravel::goldens::assert_json_matches(common::DIR, name, actual);
    }
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_schema_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    // The golden is the PHP twin's SQLite schema; the other legs check behaviour only.
    if !sqlite()? {
        return Ok(());
    }
    testing_for_rust_laravel::schema::assert_matches_golden(
        common::DIR,
        "contract/schema.sqlite.json",
        &[
            "categories",
            "placements",
            "advertisements",
            "advertisement_placement",
            "advertisement_events",
        ],
    )
    .await
}

/// A float as PHP's `JSON_PRESERVE_ZERO_FRACTION` writes it.
fn float(value: f64) -> Value {
    json!(value)
}

/// `Targeting::toArray()` in the pretty fixture: floats keep their fraction.
fn array(targeting: &Targeting) -> Value {
    json!({
        "countries": targeting.countries,
        "exclude_countries": targeting.exclude_countries,
        "center": targeting.center.map(|center| json!({
            "latitude": float(center.latitude()),
            "longitude": float(center.longitude()),
        })),
        "radius_km": targeting.radius_km.map(float),
    })
}

fn coordinates(latitude: f64, longitude: f64) -> Coordinates {
    Coordinates::new(latitude, longitude).expect("valid coordinates")
}

#[test]
// The cases mirror the PHP twin's fixture test one for one.
#[allow(clippy::too_many_lines)]
fn the_targeting_matches_the_php_twin() {
    let inputs = [
        ("empty", json!([])),
        (
            "countries",
            json!({"countries": ["sk", "SK", "", 5, "cz", "Cz"], "exclude_countries": "de"}),
        ),
        (
            "exclude_and_radius",
            json!({"exclude_countries": ["de", "AT"], "center": {"latitude": "48.1486", "longitude": 17.1077}, "radius_km": "50"}),
        ),
        (
            "bad_center",
            json!({"center": {"latitude": "north", "longitude": 1}, "radius_km": 10}),
        ),
        (
            "center_without_radius",
            json!({"center": {"latitude": 48, "longitude": 17}}),
        ),
        ("radius_without_center", json!({"radius_km": 25.5})),
        (
            "junk_radius",
            json!({"countries": ["us"], "center": {"latitude": 40.7128, "longitude": -74.006}, "radius_km": "far"}),
        ),
        (
            "numeric_strings",
            json!({"center": {"latitude": " 52.52", "longitude": "13.405 "}, "radius_km": "1e2"}),
        ),
    ];
    let mut parsed = Map::new();
    for (name, input) in inputs {
        let targeting = Targeting::from_value(&input);
        parsed.insert(
            name.to_owned(),
            json!({
                "input": input,
                "array": array(&targeting),
                "json": serde_json::to_string(&targeting).expect("encodes"),
                "empty": targeting.is_empty(),
            }),
        );
    }

    let rules = [
        ("global", Targeting::default()),
        ("sk_only", Targeting::countries(["sk"])),
        ("not_sk", Targeting::default().excluding(["SK"])),
        ("sk_or_cz_not_cz", Targeting::countries(["SK", "CZ"]).excluding(["cz"])),
        (
            "near_bratislava",
            Targeting::default().within(coordinates(48.1486, 17.1077), 50.0),
        ),
        (
            "sk_near_vienna",
            Targeting::countries(["SK", "AT"]).within(coordinates(48.2082, 16.3738), 60.0),
        ),
    ];
    let viewers: [(&str, Viewer); 9] = [
        ("code_sk", Viewer::Country("SK".to_owned())),
        ("code_lower_cz", Viewer::Country(" cz ".to_owned())),
        ("code_blank", Viewer::Country("  ".to_owned())),
        ("coords_bratislava", Viewer::Coordinates(coordinates(48.15, 17.11))),
        ("coords_berlin", Viewer::Coordinates(coordinates(52.52, 13.405))),
        (
            "location_sk_bratislava",
            Viewer::Location(location("SK", 48.1486, 17.1077, "Bratislava", "")),
        ),
        (
            "location_at_no_coords",
            Viewer::Location(location("AT", 0.0, 0.0, "", "")),
        ),
        (
            "location_no_country",
            Viewer::Location(location("", 48.2082, 16.3738, "Vienna", "")),
        ),
        ("location_unplaced", Viewer::Location(location("", 0.0, 0.0, "", ""))),
    ];
    let mut matches = Map::new();
    for (rule, targeting) in &rules {
        let mut row = Map::new();
        for (viewer, value) in &viewers {
            row.insert(
                (*viewer).to_owned(),
                json!({
                    "strict": targeting.matches(value, false),
                    "lenient": targeting.matches(value, true),
                }),
            );
        }
        matches.insert((*rule).to_owned(), Value::Object(row));
    }
    let mut can_place = Map::new();
    can_place.insert("null".to_owned(), json!(Targeting::can_place(None)));
    for (viewer, value) in &viewers {
        can_place.insert((*viewer).to_owned(), json!(Targeting::can_place(Some(value))));
    }
    let distance = coordinates(48.1486, 17.1077).distance_to(&coordinates(48.2082, 16.3738)) / 1000.0;
    let distance = (distance * 1_000_000.0).round() / 1_000_000.0;

    let actual = json!({
        "parsed": parsed,
        "matches": matches,
        "can_place": can_place,
        "distances": {"bratislava_vienna_km": distance},
    });
    testing_for_rust_laravel::goldens::assert_bytes_match(
        common::DIR,
        "contract/targeting.json",
        common::php_json(&actual).as_bytes(),
    );
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

#[laravel::test(app = common::create)]
// The cases mirror the PHP twin's fixture test one for one.
#[allow(clippy::too_many_lines)]
async fn the_text_ad_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let sized = create!(Placement {
        name: Translations::single("en", "Sidebar"),
        width: Some(300),
        height: Some(250),
    })
    .await?;
    let wide = create!(Placement {
        slug: "leaderboard".to_owned(),
        name: Translations::single("en", "Leaderboard"),
        width: Some(728),
    })
    .await?;
    let plain = create!(Placement {
        slug: "12345".to_owned(),
        name: Translations::single("en", "Digits"),
    })
    .await?;

    let api = advertisements().await?;
    let priced = api
        .create(
            AdvertisementData::new("Buy <widgets> & more")
                .price(Money::of_major("1234.50", "EUR")?)
                .description("The \"best\" widgets"),
        )
        .await?;
    let free = api
        .create(AdvertisementData::new("Free ad").without_price().description(""))
        .await?;
    let dollar = api
        .create(AdvertisementData::new("Dollar ad").price(Money::of_minor("-1999", "USD")?))
        .await?;
    locale::set("sk");
    let priced = api
        .update(
            &priced,
            AdvertisementData::new("Kúpte widgety").description("Najlepšie"),
        )
        .await?;
    locale::set("en");

    let base = priced.id;
    let relative = |html: String| {
        html.replace(
            &format!("data-advertisement=\"{}\"", priced.id),
            "data-advertisement=\"{1}\"",
        )
        .replace(
            &format!("data-advertisement=\"{}\"", free.id),
            &format!("data-advertisement=\"{{{}}}\"", free.id - base + 1),
        )
        .replace(
            &format!("data-advertisement=\"{}\"", dollar.id),
            &format!("data-advertisement=\"{{{}}}\"", dollar.id - base + 1),
        )
    };
    let render = async |ad: &Advertisement, placement: PlacementRef, attributes: Vec<(String, String)>| {
        api.render(ad, &placement, &attributes).await.map(relative)
    };

    let mut html = Map::new();
    html.insert("sized".into(), json!(render(&priced, (&sized).into(), vec![]).await?));
    html.insert(
        "sized_by_slug".into(),
        json!(render(&priced, sized.slug.as_str().into(), vec![]).await?),
    );
    html.insert(
        "width_only".into(),
        json!(render(&priced, "leaderboard".into(), vec![]).await?),
    );
    html.insert(
        "no_dimensions".into(),
        json!(render(&priced, (&plain).into(), vec![]).await?),
    );
    html.insert(
        "digit_slug".into(),
        json!(render(&priced, "12345".into(), vec![]).await?),
    );
    html.insert(
        "unknown_placement".into(),
        json!(render(&priced, "nowhere".into(), vec![]).await?),
    );
    html.insert(
        "id_placement".into(),
        json!(render(&free, sized.id.into(), vec![]).await?),
    );
    html.insert(
        "free_blank_description".into(),
        json!(render(&free, (&sized).into(), vec![]).await?),
    );
    html.insert(
        "negative_usd".into(),
        json!(render(&dollar, (&plain).into(), vec![]).await?),
    );
    html.insert(
        "attributes".into(),
        json!(
            render(
                &priced,
                (&sized).into(),
                pairs(&[
                    ("class", "ad"),
                    ("id", "slot-1"),
                    ("data-note", "\"><script>"),
                    ("style", "border:0"),
                ]),
            )
            .await?
        ),
    );
    html.insert(
        "attributes_override".into(),
        json!(
            render(
                &priced,
                (&plain).into(),
                pairs(&[("data-advertisement", "x"), ("title", "Tom & Jerry's"), ("class", ""),]),
            )
            .await?
        ),
    );
    locale::set("sk");
    html.insert("slovak".into(), json!(render(&priced, (&sized).into(), vec![]).await?));
    html.insert(
        "slovak_usd".into(),
        json!(render(&dollar, (&sized).into(), vec![]).await?),
    );
    locale::set("de");
    html.insert(
        "german_falls_back".into(),
        json!(render(&free, (&sized).into(), vec![]).await?),
    );
    locale::set("en");

    let bucket = async |placement: PlacementRef| priced.creative_bucket_name(&placement).await;
    let buckets = json!({
        "model": bucket((&sized).into()).await?,
        "id": bucket(wide.id.into()).await?,
        "slug": bucket("leaderboard".into()).await?,
        "unknown_slug": bucket("nowhere".into()).await?,
        "digit_slug": bucket("12345".into()).await?,
        "digit_id": bucket(wide.id.to_string().into()).await?,
        "unknown_digits": bucket("999999".into()).await?,
        "unknown_id": bucket(999_999.into()).await?,
        "fallback": priced.fallback_creative_bucket(),
        "display_variant": priced.display_variant(),
    });

    assert_golden("contract/text-ad.json", &json!({"html": html, "buckets": buckets}))
}

fn create_recording() -> Application {
    common::recording(common::configure()).create()
}

fn hours(hours: i64) -> SignedDuration {
    SignedDuration::from_hours(hours)
}

fn now() -> Timestamp {
    laravel::now().timestamp()
}

/// PHP's `toIso8601String()` in UTC.
fn iso(at: Option<Timestamp>) -> Value {
    at.map_or(Value::Null, |at| {
        json!(at.strftime("%Y-%m-%dT%H:%M:%S+00:00").to_string())
    })
}

struct Ids {
    advertisement: i64,
    category: i64,
    placement: i64,
    user: i64,
    event: i64,
}

impl Ids {
    fn rel(&self, id: Option<i64>, kind: &str) -> Value {
        let base = match kind {
            "advertisement" => self.advertisement,
            "category" => self.category,
            "placement" => self.placement,
            "user" => self.user,
            _ => self.event,
        };
        id.map_or(Value::Null, |id| json!(id - base + 1))
    }

    fn ads(&self, ads: &[Advertisement]) -> Value {
        Value::Array(ads.iter().map(|ad| self.rel(Some(ad.id), "advertisement")).collect())
    }

    fn message(&self, text: &str) -> String {
        let Some(start) = text.find("Advertisement [") else {
            return text.to_owned();
        };
        let open = start + "Advertisement [".len();
        let Some(close) = text[open..].find(']') else {
            return text.to_owned();
        };
        let id: i64 = text[open..open + close].parse().unwrap_or_default();
        format!(
            "{}{{{}}}{}",
            &text[..open],
            id - self.advertisement + 1,
            &text[open + close..]
        )
    }
}

async fn error_of<T>(
    result: impl Future<Output = Result<T, advertisements_for_rust_laravel::AdvertisementsError>>,
) -> String {
    match result.await {
        Ok(_) => panic!("Expected the call to throw."),
        Err(error) => error.to_string(),
    }
}

async fn by_id(query: laravel::db::Builder<Advertisement>) -> laravel::Result<Vec<Advertisement>> {
    query.order_by(Advertisement::id.asc()).get().await
}

fn counts(rows: Vec<(String, i64)>) -> Value {
    Value::Object(rows.into_iter().map(|(code, count)| (code, json!(count))).collect())
}

async fn scopes(api: &dyn AdvertisementsApi, ids: &Ids, author: &common::User) -> laravel::Result<Value> {
    let kept = || Advertisement::query().filter(Advertisement::kept());
    let footer = Placement::query()
        .filter(Placement::slug.eq("footer-banner".to_owned()))
        .value(Placement::id)
        .await?
        .unwrap_or_default();
    let cars = Category::query()
        .filter(Category::slug.eq("cars".to_owned()))
        .value(Category::id)
        .await?
        .unwrap_or_default();
    Ok(json!({
        "query": ids.ads(&by_id(api.query()).await?),
        "published": ids.ads(&by_id(kept().filter(Advertisement::published())).await?),
        "active": ids.ads(&by_id(api.active()).await?),
        "scheduled": ids.ads(&by_id(kept().filter(Advertisement::scheduled())).await?),
        "expired": ids.ads(&by_id(kept().filter(Advertisement::expired())).await?),
        "draft": ids.ads(&by_id(kept().filter(Advertisement::draft())).await?),
        "archived": ids.ads(&by_id(kept().filter(Advertisement::archived())).await?),
        "in_sidebar": ids.ads(&by_id(api.in_placement(&"sidebar".into()).await?).await?),
        "in_digits": ids.ads(&by_id(api.in_placement(&"12345".into()).await?).await?),
        "for_placement_footer_id": ids.ads(&by_id(kept().for_placement(&footer.to_string().into()).await?).await?),
        "for_placement_unknown": ids.ads(&by_id(kept().for_placement(&"nowhere".into()).await?).await?),
        "in_category_vehicles": ids.ads(&by_id(kept().in_category(&"vehicles".into(), false).await?).await?),
        "in_category_vehicles_tree": ids.ads(&by_id(kept().in_category(&"vehicles".into(), true).await?).await?),
        "in_category_cars_tree_by_id": ids.ads(&by_id(kept().in_category(&CategoryRef::from(cars.to_string()), true).await?).await?),
        "in_category_unknown": ids.ads(&by_id(kept().in_category(&"nope".into(), false).await?).await?),
        "for_author": ids.ads(&by_id(kept().filter(Advertisement::for_author(&r(author)))).await?),
        "trashed": ids.ads(&by_id(Advertisement::query().filter(Advertisement::only_trashed())).await?),
    }))
}

async fn statuses(ids: &Ids) -> laravel::Result<Value> {
    let mut statuses = Map::new();
    for ad in by_id(Advertisement::query()).await? {
        statuses.insert(
            ids.rel(Some(ad.id), "advertisement").to_string(),
            json!({"status": ad.effective_status().as_str(), "active": ad.is_active()}),
        );
    }
    Ok(Value::Object(statuses))
}

/// The raw stored JSON of `column`, decoded (the PHP `json_decode(getRawOriginal(…))`).
async fn raw_json(table: &str, column: &str, id: i64) -> laravel::Result<Value> {
    let raw: Option<String> = db::table(table)
        .filter(db::col("id").eq(id))
        .value::<Option<String>>(db::raw!(db::AssertSqlSafe(cast(column, "text")?)))
        .await?
        .flatten();
    Ok(raw.map_or(Value::Null, |raw| serde_json::from_str(&raw).unwrap_or(Value::Null)))
}

async fn raw_text(column: &str, id: i64) -> laravel::Result<Option<String>> {
    Ok(db::table("advertisements")
        .filter(db::col("id").eq(id))
        .value::<Option<String>>(db::raw!(db::AssertSqlSafe(cast(column, "text")?)))
        .await?
        .flatten())
}

async fn raw_float(column: &str, id: i64) -> laravel::Result<Value> {
    let value: Option<f64> = db::table("advertisements")
        .filter(db::col("id").eq(id))
        .value::<Option<f64>>(db::raw!(db::AssertSqlSafe(cast(column, "double precision")?)))
        .await?
        .flatten();
    Ok(value.map_or(Value::Null, |value| json!(value)))
}

#[laravel::test(app = create_recording)]
// The scenario mirrors the PHP twin's fixture test step by step.
#[allow(clippy::too_many_lines)]
async fn the_scenario_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-01-02T03:04:05Z".parse::<Timestamp>()?);
    common::fake_geolocation(&app);
    let api = advertisements().await?;

    let author = common::user().await?;
    let category = async |names: Translations, slug: Option<&str>, parent: Option<i64>| {
        let slug = slug.map_or_default(str::to_owned);
        create!(Category {
            slug,
            name: names,
            parent_id: parent,
        })
        .await
    };
    let vehicles = category(
        Translations::from_pairs([("en", "Vehicles"), ("sk", "Vozidlá")]),
        None,
        None,
    )
    .await?;
    let cars = category(Translations::single("en", "Cars"), None, Some(vehicles.id)).await?;
    let suvs = category(Translations::single("en", "SUVs"), None, Some(cars.id)).await?;
    let boats = category(
        Translations::from_pairs([("en", "Boats"), ("de", "Boote")]),
        Some("boats"),
        None,
    )
    .await?;
    category(Translations::single("sk", "Len po slovensky"), None, None).await?;

    let sidebar = create!(Placement {
        name: Translations::from_pairs([("en", "Sidebar"), ("sk", "Bočný panel")]),
        width: Some(300),
        height: Some(250),
    })
    .await?;
    let footer = create!(Placement {
        name: Translations::single("en", "Footer Banner"),
        width: Some(728),
        height: Some(90),
    })
    .await?;
    let top = create!(Placement {
        slug: "top".to_owned(),
        name: Translations::single("en", "Top"),
    })
    .await?;
    let digits = create!(Placement {
        slug: "12345".to_owned(),
        name: Translations::single("en", "Digits"),
    })
    .await?;

    let sale = api
        .create(
            AdvertisementData::from_decimal("Summer Sale", "19.99", None)?
                .category("vehicles")
                .description("Hot deals")
                .author(r(&author))
                .meta(Meta::from_pairs([("source", json!("web")), ("priority", json!(2))])),
        )
        .await?;
    let sale2 = api
        .create(AdvertisementData::from_minor("Summer Sale", "0500", Some("USD"))?.category(cars.id))
        .await?;
    locale::set("sk");
    let fruit = api
        .create(
            AdvertisementData::new("Čerstvé ovocie")
                .without_price()
                .category(suvs.id.to_string())
                .description("Zo záhrady"),
        )
        .await?;
    locale::set("en");
    let later = api
        .create(
            AdvertisementData::new("Winter Tyres")
                .price(Money::of_major("120", "EUR")?)
                .published_at(now() + hours(24))
                .expires_at(now() + hours(240)),
        )
        .await?;
    let gone = api
        .create(
            AdvertisementData::new("Old Offer")
                .published_at(now() - hours(72))
                .expires_at(now() - hours(24)),
        )
        .await?;
    let mystery = api
        .create(AdvertisementData::new("Mystery").category("nope").without_author())
        .await?;

    app.travel(SignedDuration::from_mins(1));

    let sale = api.publish(&sale, None).await?;
    let sale2 = api.publish(&sale2, Some(now() + hours(2))).await?;
    let fruit = api.expire(&fruit, Some(now() + hours(120))).await?;
    let fruit = api.publish(&fruit, None).await?;
    let gone = api.archive(&gone).await?;
    let gone = api.expire(&gone, None).await?;
    let later = api.unpublish(&later).await?;
    let later = api
        .update(
            &later,
            AdvertisementData::new("Winter Tyres Sale")
                .price(Money::of_major("99.50", "USD")?)
                .author(r(&author)),
        )
        .await?;
    let sale = api
        .update(
            &sale,
            AdvertisementData::new("Summer Sale")
                .without_description()
                .expires_at(now() + hours(720)),
        )
        .await?;
    locale::set("sk");
    let sale = api
        .update(
            &sale,
            AdvertisementData::new("Letný výpredaj").meta(Meta::from_pairs([("source", json!("print"))])),
        )
        .await?;
    locale::set("en");
    let mystery = api
        .update(
            &mystery,
            AdvertisementData::new("Mystery")
                .category(&boats)
                .without_price()
                .without_author(),
        )
        .await?;

    app.travel(SignedDuration::from_mins(1));

    api.for_ad(&sale)
        .placements()
        .attach(&["sidebar".into(), (&footer).into(), "missing".into()])
        .await?;
    api.for_ad(&sale).placements().attach(&[sidebar.id.into()]).await?;
    api.for_ad(&fruit)
        .placements()
        .sync(&[footer.id.to_string().into(), "top".into()])
        .await?;
    api.for_ad(&fruit)
        .placements()
        .sync(&["top".into(), "12345".into()])
        .await?;
    api.for_ad(&sale2).placements().attach(&["sidebar".into()]).await?;
    api.for_ad(&fruit)
        .placements()
        .detach(&["top".into(), "missing".into()])
        .await?;

    let runs_in = json!({
        "sale_sidebar_slug": api.for_ad(&sale).runs_in(&"sidebar".into()).await?,
        "sale_footer_id": api.for_ad(&sale).runs_in(&footer.id.into()).await?,
        "sale_top": api.for_ad(&sale).runs_in(&(&top).into()).await?,
        "fruit_digits": api.for_ad(&fruit).runs_in(&"12345".into()).await?,
        "fruit_unknown": api.for_ad(&fruit).runs_in(&"nowhere".into()).await?,
    });

    app.travel(SignedDuration::from_mins(1));

    api.for_ad(&sale)
        .track(Some("sidebar".into()))
        .await?
        .impression(Some(
            ImpressionData::new()
                .ip("1.2.3.4")
                .user_agent("Mozilla/5.0")
                .referrer("https://example.com/a?b=c")
                .meta(Meta::from_pairs([("campaign", "summer"), ("ip", "overridden")])),
        ))
        .await?;
    api.for_ad(&sale)
        .track(Some("sidebar".into()))
        .await?
        .impression(Some(ImpressionData::new().ip("5.6.7.8")))
        .await?;
    api.for_ad(&sale)
        .track(Some((&footer).into()))
        .await?
        .click(Some(
            ImpressionData::new()
                .ip("1.2.3.4")
                .occurred_at(now() - SignedDuration::from_mins(1)),
        ))
        .await?;
    api.for_ad(&sale)
        .track(None)
        .await?
        .impression(Some(ImpressionData::new().ip("7.7.7.7")))
        .await?;
    api.for_ad(&sale)
        .track(None)
        .await?
        .impression(Some(ImpressionData::new().ip("9.9.9.9").referrer("")))
        .await?;
    api.for_ad(&fruit)
        .track(Some("12345".into()))
        .await?
        .click(None)
        .await?;
    api.for_ad(&fruit)
        .track(Some(digits.id.to_string().into()))
        .await?
        .impression(Some(ImpressionData::new().ip("1.2.3.4")))
        .await?;

    let first_event = AdvertisementEvent::query()
        .order_by(AdvertisementEvent::id.asc())
        .value(AdvertisementEvent::id)
        .await?
        .unwrap_or_default();
    let ids = Ids {
        advertisement: sale.id,
        category: vehicles.id,
        placement: sidebar.id,
        user: author.id,
        event: first_event,
    };

    let errors = json!({
        "draft": ids.message(&error_of(api.for_ad(&later).track(None)).await),
        "scheduled": ids.message(&error_of(api.for_ad(&sale2).track(Some("sidebar".into()))).await),
        "archived": ids.message(&error_of(api.for_ad(&gone).track(None)).await),
        "not_in_placement_slug": ids.message(&error_of(api.for_ad(&sale).track(Some("top".into()))).await),
        "not_in_placement_model": ids.message(&error_of(api.for_ad(&sale).track(Some((&top).into()))).await),
        "not_in_placement_id": ids.message(&error_of(api.for_ad(&sale).track(Some(999_999.into()))).await),
        "unknown_placement": ids.message(&error_of(api.for_ad(&sale).track(Some("nowhere".into()))).await),
    });

    let mut stats = Map::new();
    for (name, ad) in [("sale", &sale), ("fruit", &fruit), ("later", &later)] {
        let ad = Advertisement::query().find(ad.id).await?.expect("the ad exists");
        stats.insert(
            name.to_owned(),
            json!({
                "impressions": ad.impressions(),
                "clicks": ad.clicks(),
                "ctr": ad.ctr(),
                "impressions_by_country": counts(ad.impressions_by_country().await?),
                "clicks_by_country": counts(ad.clicks_by_country().await?),
            }),
        );
    }

    api.delete(&mystery).await?;
    let dupe = api
        .create(AdvertisementData::new("Mystery").price(Money::of_minor(0, "EUR")?))
        .await?;
    let mut dupe = api.publish(&dupe, None).await?;

    let mut sale = Advertisement::query().find(sale.id).await?.expect("the ad exists");
    sale.set_targeting(Some(Targeting::countries(["sk"]))).await?;
    let mut sale2 = Advertisement::query().find(sale2.id).await?.expect("the ad exists");
    sale2
        .set_targeting(Some(Targeting::default().excluding(["SK"])))
        .await?;
    let mut fruit = Advertisement::query().find(fruit.id).await?.expect("the ad exists");
    fruit
        .set_targeting(Some(Targeting::default().within(coordinates(48.1486, 17.1077), 50.0)))
        .await?;
    dupe.set_targeting(Some(Targeting::default())).await?;

    let viewers: [(&str, Option<Viewer>); 8] = [
        ("code_sk", Some(Viewer::Country("SK".to_owned()))),
        ("code_de", Some(Viewer::Country("de".to_owned()))),
        ("code_blank", Some(Viewer::Country(String::new()))),
        (
            "coords_bratislava",
            Some(Viewer::Coordinates(coordinates(48.15, 17.11))),
        ),
        (
            "location_sk",
            Some(Viewer::Location(location("SK", 48.1486, 17.1077, "", ""))),
        ),
        (
            "location_at_no_coords",
            Some(Viewer::Location(location("AT", 0.0, 0.0, "", ""))),
        ),
        (
            "location_unplaced",
            Some(Viewer::Location(location("", 0.0, 0.0, "", ""))),
        ),
        ("null", None),
    ];
    let mut targeted = Map::new();
    for (unknown, untargeted) in [
        ("untargeted_only", true),
        ("untargeted_only", false),
        ("all", true),
        ("all", false),
    ] {
        let policy = TargetingPolicy {
            untargeted_match: untargeted,
            unknown_matches: unknown == "all",
        };
        let key = format!("{unknown}/{}", if untargeted { "untargeted" } else { "targeted_only" });
        let mut row = Map::new();
        for (name, viewer) in &viewers {
            let query = api.query().targeted_at_with(viewer.as_ref(), policy).await?;
            row.insert((*name).to_owned(), ids.ads(&by_id(query).await?));
        }
        targeted.insert(key, Value::Object(row));
    }
    let located: fn(&str) -> Location = |country| match country {
        "SK" => location("SK", 48.1486, 17.1077, "", ""),
        _ => location(country, 0.0, 0.0, "", ""),
    };
    targeted.insert(
        "in_sidebar_sk".into(),
        ids.ads(
            &by_id(
                api.targeted_in(&"sidebar".into(), Some(Viewer::Location(located("SK"))))
                    .await?,
            )
            .await?,
        ),
    );
    targeted.insert(
        "in_sidebar_de".into(),
        ids.ads(
            &by_id(
                api.targeted_in(&"sidebar".into(), Some(Viewer::Location(located("DE"))))
                    .await?,
            )
            .await?,
        ),
    );

    let mut at = Map::new();
    at.insert(
        "start".into(),
        json!({"scopes": scopes(&*api, &ids, &author).await?, "statuses": statuses(&ids).await?}),
    );
    app.travel(SignedDuration::from_hours(3));
    at.insert(
        "plus_3_hours".into(),
        json!({"scopes": scopes(&*api, &ids, &author).await?, "statuses": statuses(&ids).await?}),
    );
    app.travel(SignedDuration::from_hours(6 * 24));
    at.insert(
        "plus_6_days".into(),
        json!({"scopes": scopes(&*api, &ids, &author).await?, "statuses": statuses(&ids).await?}),
    );

    let mut ads = Vec::new();
    for ad in by_id(Advertisement::query()).await? {
        ads.push(json!({
            "id": ids.rel(Some(ad.id), "advertisement"),
            "author_type": ad.author_type,
            "author_id": ids.rel(ad.author_id, "user"),
            "name": raw_json("advertisements", "name", ad.id).await?,
            "slug": raw_json("advertisements", "slug", ad.id).await?,
            "category_id": ids.rel(ad.category_id, "category"),
            "description": raw_json("advertisements", "description", ad.id).await?,
            "price": raw_text("price", ad.id).await?,
            "currency": ad.currency,
            "meta": raw_json("advertisements", "meta", ad.id).await?,
            "targeting": raw_json("advertisements", "targeting", ad.id).await?,
            "target_latitude": raw_float("target_latitude", ad.id).await?,
            "target_longitude": raw_float("target_longitude", ad.id).await?,
            "impressions_count": ad.impressions_count,
            "clicks_count": ad.clicks_count,
            "status": ad.status.as_str(),
            "published_at": iso(ad.published_at),
            "expires_at": iso(ad.expires_at),
            "created_at": iso(ad.created_at),
            "updated_at": iso(ad.updated_at),
            "deleted_at": iso(ad.deleted_at),
            "translated": {
                "name_en": ad.name_in("en"),
                "name_sk": ad.name_in("sk"),
                "name_de": ad.name_in("de"),
                "description_de": ad.description_in("de"),
            },
        }));
    }
    let mut categories = Vec::new();
    for category in Category::query().order_by(Category::id.asc()).get().await? {
        let descendants: Vec<Value> = category
            .descendants()
            .await?
            .iter()
            .map(|child| ids.rel(Some(child.id), "category"))
            .collect();
        categories.push(json!({
            "id": ids.rel(Some(category.id), "category"),
            "slug": category.slug,
            "name": raw_json("categories", "name", category.id).await?,
            "parent_id": ids.rel(category.parent_id, "category"),
            "descendants": descendants,
        }));
    }
    let mut placements_rows = Vec::new();
    for placement in Placement::query().order_by(Placement::id.asc()).get().await? {
        placements_rows.push(json!({
            "id": ids.rel(Some(placement.id), "placement"),
            "slug": placement.slug,
            "name": raw_json("placements", "name", placement.id).await?,
            "width": placement.width,
            "height": placement.height,
        }));
    }
    let pivot: Vec<Value> = AdvertisementPlacement::query()
        .order_by(AdvertisementPlacement::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|row| {
            json!({
                "advertisement": ids.rel(Some(row.advertisement_id), "advertisement"),
                "placement": ids.rel(Some(row.placement_id), "placement"),
                "meta": row.meta,
                "created_at": iso(row.created_at),
                "updated_at": iso(row.updated_at),
            })
        })
        .collect();
    let mut event_rows = Vec::new();
    for event in AdvertisementEvent::query()
        .order_by(AdvertisementEvent::id.asc())
        .get()
        .await?
    {
        event_rows.push(json!({
            "id": ids.rel(Some(event.id), "event"),
            "advertisement": ids.rel(Some(event.advertisement_id), "advertisement"),
            "placement": ids.rel(event.placement_id, "placement"),
            "country_code": event.country_code,
            "type": event.r#type.as_str(),
            "occurred_at": iso(Some(event.occurred_at)),
            "meta": raw_json("advertisement_events", "meta", event.id).await?,
            "created_at": iso(event.created_at),
        }));
    }
    let rows = json!({
        "advertisements": ads,
        "categories": categories,
        "placements": placements_rows,
        "advertisement_placement": pivot,
        "advertisement_events": event_rows,
    });

    app.travel(SignedDuration::from_hours(30 * 24));
    api.prune(1000).await?;

    let after_prune = json!({
        "advertisements": ids.ads(&by_id(Advertisement::query()).await?),
        "advertisement_placement": AdvertisementPlacement::query()
            .order_by(AdvertisementPlacement::id.asc())
            .get()
            .await?
            .into_iter()
            .map(|row| json!([
                ids.rel(Some(row.advertisement_id), "advertisement"),
                ids.rel(Some(row.placement_id), "placement"),
            ]))
            .collect::<Vec<_>>(),
        "advertisement_events": AdvertisementEvent::query()
            .order_by(AdvertisementEvent::id.asc())
            .pluck(AdvertisementEvent::id)
            .await?
            .into_iter()
            .map(|id| ids.rel(Some(id), "event"))
            .collect::<Vec<_>>(),
    });

    let events: Vec<Value> = common::EVENTS
        .lock()
        .map_or_default(|events| events.clone())
        .into_iter()
        .map(|mut event| {
            for (key, kind) in [
                ("advertisement", "advertisement"),
                ("placement", "placement"),
                ("event_row", "event"),
            ] {
                if let Some(value) = event.get(key).cloned() {
                    event[key] = ids.rel(value.as_i64(), kind);
                }
            }
            event
        })
        .collect();

    let counter_columns: Vec<&str> = AdvertisementEventType::CASES
        .iter()
        .map(|kind| kind.counter_column())
        .collect();
    assert_golden(
        "contract/scenario.json",
        &json!({
            "enums": {
                "statuses": AdvertisementStatus::to_options(),
                "event_types": AdvertisementEventType::to_options(),
                "counter_columns": counter_columns,
            },
            "errors": errors,
            "runs_in": runs_in,
            "stats": stats,
            "events": events,
            "rows": rows,
            "at": at,
            "targeted": targeted,
            "after_prune": after_prune,
        }),
    )
}
