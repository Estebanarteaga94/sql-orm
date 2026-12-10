#![cfg(feature = "static-sql")]

use std::{env, process::Command};

#[test]
fn sql003_macro_ui() {
    // trybuild compiles a separate consumer manifest. Give its rustc the same
    // snapshot in a child process without changing the parallel test environment.
    let snapshot = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../sql-orm-sqlserver/tests/fixtures/static_catalog/model_snapshot.json"
    );
    if env::var("SQL_ORM_SNAPSHOT").as_deref() != Ok(snapshot) {
        let status = Command::new(env::current_exe().unwrap())
            .args(["--exact", "sql003_macro_ui", "--nocapture"])
            .env("SQL_ORM_SNAPSHOT", snapshot)
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let tests = trybuild::TestCases::new();
    tests.pass("tests/ui/sql003_valid.rs");
    tests.compile_fail("tests/ui/sql003_unknown_column.rs");
    tests.compile_fail("tests/ui/sql003_missing_parameter.rs");
    tests.compile_fail("tests/ui/sql003_dynamic_string.rs");
    tests.compile_fail("tests/ui/sql003_syntax.rs");
}
