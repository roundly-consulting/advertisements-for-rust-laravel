//! Placements: a string slug, a translatable name, optional pixel dimensions and soft deletes.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("placements", |table| {
            table.id();
            table.string("slug");
            table.unique(["slug"]).name("placements_slug_slug_unique");
            table.jsonb("name");
            table.integer("width").unsigned().nullable();
            table.integer("height").unsigned().nullable();
            table.jsonb("meta").nullable();
            table.timestamps();
            table.soft_deletes();
        })
        .await
}
