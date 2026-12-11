use sql_orm::prelude::*;

#[derive(Clone, Entity)]
struct Parent {
    id: i64,
    #[orm(has_many(foreign_key = parent_id))]
    children: Vec<Child>,
}

#[derive(Clone, Entity)]
struct Child {
    id: i64,
    #[orm(foreign_key(entity = Parent, column = id))]
    parent_id: i64,
}

#[derive(DbContext)]
struct Db {
    parents: DbSet<Parent>,
    children: DbSet<Child>,
}

fn invalid(db: &Db, child: &mut Child) {
    let mut entry = db.entry(child);
    let _wrong_root = entry.load(Parent::Children);
    let _no_collection = entry.load(Child::Parent);
}

fn main() {}
