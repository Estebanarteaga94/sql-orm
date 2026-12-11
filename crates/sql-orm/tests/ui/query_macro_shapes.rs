use sql_orm::prelude::*;

#[derive(Entity, Clone, Debug)]
#[orm(table = "items")]
struct Item {
    #[orm(primary_key)]
    id: i64,
}

fn check(items: DbSet<Item>) {
    let _ = query! { from i: Item in (items.query()); where outside.id == 1; };
    let _ = query! { from i: Item in (items.query()); take 10; page 1 size 2; };
    let _ = query! { from i: Item in (items.query()); include i.related; select Item { id: i.id }; };
    let _ = query! { from i: Item in (items.query()); where exists i.related as r (r.id > 0); order by r.id asc; };
}
fn main() {}
