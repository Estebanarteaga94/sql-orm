use sql_orm::prelude::*;

#[derive(Clone, Entity)]
#[orm(schema = "defaults_test", table = "accounts")]
struct Account {
    id: i64,
    #[orm(has_default = true)]
    active: bool,
}

#[derive(Clone)]
struct Enabled(bool);

#[derive(Clone)]
struct Profile {
    id: i64,
    active: Enabled,
}

fn encode(value: &Enabled) -> bool {
    value.0
}

fn decode(value: bool) -> Result<Enabled, std::convert::Infallible> {
    Ok(Enabled(value))
}

struct ProfileMap;

#[entity_mapping(Profile)]
impl EntityConfiguration<Profile> for ProfileMap {
    fn configure(b: &mut EntityBuilder<Profile>) {
        b.to_table("profiles").has_schema("defaults_test");
        b.has_key(Profile::id);
        b.property(Profile::active)
            .has_conversion(encode, decode)
            .has_default(true);
    }
}

#[derive(DbContext)]
struct AppDb {
    accounts: DbSet<Account>,
    profiles: MappedDbSet<ProfileMap>,
}

fn main() {
    print!("{}", sql_orm::model_snapshot_json_from_source::<AppDb>().unwrap());
}
