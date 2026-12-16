//! Impression and click rows.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("advertisement_events", |table| {
            table.id();
            table.foreign_id("advertisement_id").constrained().cascade_on_delete();
            table.foreign_id("placement_id").nullable().constrained().null_on_delete();
            table.string("type").index();
            table.timestamp("occurred_at").index();
            table.jsonb("meta").nullable();
            table.timestamps();
        })
        .await
}
