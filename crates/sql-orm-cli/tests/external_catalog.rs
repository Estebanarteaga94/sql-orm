use sql_orm_query::CompiledQuery;
use sql_orm_sqlserver::static_sql::Catalog;
use sql_orm_tiberius::MssqlConnection;
use std::{fs, process::Command};

#[test]
fn catalog_requires_an_explicit_connection() {
    let result = Command::new(env!("CARGO_BIN_EXE_sql-orm-cli"))
        .args(["catalog", "describe", "dbo.hidden_marker"])
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert_eq!(
        String::from_utf8_lossy(&result.stderr).trim(),
        "catalog command requires DATABASE_URL"
    );
}

#[test]
#[ignore = "requires a disposable SQL Server database"]
fn external_view_shape_roundtrips_and_detects_drift() {
    let url = std::env::var("SQL_ORM_TEST_CONNECTION_STRING").unwrap();
    let object = format!("dbo.sql004_view_{}", std::process::id());
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut conn = runtime.block_on(MssqlConnection::connect(&url)).unwrap();
    let mut execute = |sql: String| {
        runtime
            .block_on(conn.execute(CompiledQuery::new(sql, vec![])))
            .unwrap()
    };
    let cli = |action: &str, arg: &str| {
        Command::new(env!("CARGO_BIN_EXE_sql-orm-cli"))
            .args(["catalog", action, arg])
            .env("DATABASE_URL", &url)
            .output()
            .unwrap()
    };
    execute(format!(
        "EXEC(N'CREATE VIEW {object} AS SELECT CAST(7 AS int) AS id')"
    ));
    let output = cli("describe", &object);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json = String::from_utf8(output.stdout).unwrap();
    let catalog = Catalog::from_json(&json).unwrap();
    assert!(
        catalog
            .check(&format!("SELECT id FROM {object}"), 0, "dbo")
            .is_ok()
    );
    let path = std::env::temp_dir().join(format!("sql004-{}.json", std::process::id()));
    fs::write(&path, json).unwrap();
    assert!(cli("check", path.to_str().unwrap()).status.success());
    execute(format!(
        "EXEC(N'ALTER VIEW {object} AS SELECT CAST(7 AS bigint) AS id')"
    ));
    let changed = cli("check", path.to_str().unwrap());
    assert!(!changed.status.success());
    assert!(String::from_utf8_lossy(&changed.stderr).starts_with("external catalog changed"));
    execute(format!("DROP VIEW {object}"));
    let missing = cli("describe", &object);
    assert!(!missing.status.success());
    assert!(!String::from_utf8_lossy(&missing.stderr).contains(&object));
    fs::remove_file(path).unwrap();
}
