//! The join rows between advertisements and placements, with pivot meta.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("advertisement_placement", |table| {
            table.id();
            table.foreign_id("advertisement_id").constrained().cascade_on_delete();
            table.foreign_id("placement_id").constrained().cascade_on_delete();
            table.jsonb("meta").nullable();
            table.timestamps();
            table.unique(["advertisement_id", "placement_id"]);
        })
        .await
}
