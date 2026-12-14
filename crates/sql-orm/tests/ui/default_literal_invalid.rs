use sql_orm::prelude::*;

#[derive(Entity, Clone)]
struct TooWide {
    id: i64,
    #[orm(sql_type = "tinyint", has_default = 256)]
    value: i32,
}

#[derive(Entity, Clone)]
struct ExcessScale {
    id: i64,
    #[orm(precision = 4, scale = 2, has_default = Sql::decimal("1.001"))]
    value: rust_decimal::Decimal,
}

#[derive(Entity, Clone)]
struct MoneyOverflow {
    id: i64,
    #[orm(sql_type = "money", has_default = Sql::decimal("922337203685477.5808"))]
    value: rust_decimal::Decimal,
}

struct Label { id: i64, text: String }
struct LabelMap;
#[entity_mapping(Label)]
impl EntityConfiguration<Label> for LabelMap {
    fn configure(b: &mut EntityBuilder<Label>) {
        b.to_table("labels");
        b.has_key(Label::id);
        b.property(Label::text).has_default("😀").has_max_length(1);
    }
}

fn main() {}

#[derive(Entity, Clone)]
struct CustomDefault {
    id: i64,
    #[orm(unsafe_sql_type = "dbo.AccountCode", has_default = "abc")]
    code: String,
}

#[derive(Entity, Clone)]
struct IdentityDefault {
    #[orm(primary_key, identity, has_default = 1)]
    id: i64,
}

#[derive(Entity, Clone)]
struct ComputedDefault {
    id: i64,
    #[orm(unsafe_computed_sql = "[id] + 1", has_default = 1)]
    next: i64,
}

#[derive(Entity, Clone)]
struct RowversionDefault {
    id: i64,
    #[orm(rowversion, has_default = b"")]
    version: Vec<u8>,
}
