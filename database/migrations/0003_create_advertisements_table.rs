//! Advertisements: the author, translatable name / slug / description, the category, a money price,
//! meta, counters, the status snapshot and the dates, with one unique slug index per supported
//! locale (trashed rows included).

use laravel::db::AnyTransaction;
use laravel::db::sqlx::AssertSqlSafe;
use money_for_rust_laravel::{CurrencyColumn, MoneyBlueprint};
use sluggable_for_rust_laravel::{Engine, SlugIndexSpec, SlugStorage, plan};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("advertisements", |table| {
            table.id();
            // `ADVERTISEMENTS_KEY_TYPE`: the crate's `uuid-keys` / `ulid-keys` feature picks the column.
            #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
            table.nullable_morphs("author");
            #[cfg(feature = "uuid-keys")]
            table.nullable_uuid_morphs("author");
            #[cfg(feature = "ulid-keys")]
            table.nullable_ulid_morphs("author");
            table.jsonb("name");
            table.jsonb("slug");
            table.foreign_id("category_id").nullable().constrained().null_on_delete();
            table.jsonb("description").nullable();
            // PHP's `money('price', currency: 'currency')`: the amount, then its currency.
            table.money("price", CurrencyColumn::None, true);
            table.currency_code("currency", true);
            table.jsonb("meta").nullable();
            table.big_integer("impressions_count").unsigned().default("0");
            table.big_integer("clicks_count").unsigned().default("0");
            table.string("status").default("draft").index();
            table.timestamp("published_at").nullable();
            table.timestamp("expires_at").nullable();
            table.timestamps();
            table.soft_deletes();
        })
        .await?;

    let spec = SlugIndexSpec {
        table: "advertisements".to_owned(),
        column: "slug".to_owned(),
        storage: SlugStorage::LocaleMap,
        scope: Vec::new(),
        include_trashed: true,
        locales: crate::support::slugs::locales().await,
        deleted_at: "deleted_at".to_owned(),
        max_length: crate::support::slugs::max_length(),
        connection: None,
    };
    let planned = plan(&spec, Engine::of(tx.driver())).map_err(laravel::Error::from)?;
    for index in planned {
        for statement in index.statements {
            tx.query(AssertSqlSafe(statement)).unprepared().await?;
        }
    }
    Ok(())
}
