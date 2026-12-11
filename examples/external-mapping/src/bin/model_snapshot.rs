fn main() -> Result<(), sql_orm::core::OrmError> {
    println!(
        "{}",
        sql_orm::model_snapshot_json_from_source::<directory_storage::Directory>()?
    );
    Ok(())
}
