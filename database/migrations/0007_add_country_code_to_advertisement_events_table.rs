//! The viewer's country on each tracking row, for per-country reports.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("advertisement_events", |table| {
            table.string("country_code").length(2).nullable().index().after("placement_id");
        })
        .await
}
