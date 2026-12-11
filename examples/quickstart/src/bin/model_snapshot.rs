use orm_quickstart::AppDb;

fn main() -> Result<(), sql_orm::core::OrmError> {
    println!("{}", sql_orm::model_snapshot_json_from_source::<AppDb>()?);
    Ok(())
}
