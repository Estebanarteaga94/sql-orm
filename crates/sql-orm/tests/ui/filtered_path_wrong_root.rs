use sql_orm::prelude::*;

#[derive(Entity, Clone)]
struct Parent {
    id: i64,
    #[orm(has_many(foreign_key = parent_id))]
    children: Vec<Child>,
}

#[derive(Entity, Clone)]
struct Child {
    id: i64,
    #[orm(foreign_key(entity = Parent, column = id))]
    parent_id: i64,
}

fn invalid(children: DbSet<Child>) {
    children.query().include_filtered(Parent::Children, Child::id.eq(1_i64));
}

fn main() {}
