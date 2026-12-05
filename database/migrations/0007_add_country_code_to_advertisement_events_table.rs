//! The viewer's country on each tracking row, for per-country reports.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("advertisement_events", |table| {
            table.string("country_code").length(2).nullable().index().after("placement_id");
        })
        .await
}
