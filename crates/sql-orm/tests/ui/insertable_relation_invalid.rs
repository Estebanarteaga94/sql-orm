use sql_orm::prelude::*;

#[derive(Entity, Clone)]
struct Parent {
    #[orm(primary_key)]
    id: i64,
    #[orm(has_many(foreign_key = parent_id))]
    children: Vec<Child>,
}

#[derive(Entity, Clone)]
struct Child {
    #[orm(primary_key)]
    id: i64,
    #[orm(foreign_key(entity = Parent, column = id))]
    parent_id: i64,
}

#[derive(Insertable)]
#[orm(entity = Parent)]
struct ParentRow {
    id: i64,
}

#[derive(Insertable)]
#[orm(entity = Parent)]
struct InvalidGraph {
    #[orm(relation = Parent::Children)]
    children: Vec<ParentRow>,
}

fn main() {}
