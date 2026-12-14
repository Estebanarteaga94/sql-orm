use super::{
    ModelSnapshot, build_migration_plan, exporter_fixture, read_model_snapshot, run,
    temp_project_root, test_connection_string,
};
use crate::execute_database_script;
use std::{fs, path::PathBuf};

#[test]
fn mixed_context_default_migrations() {
    exercise_default_migrations(None);
}

#[test]
#[ignore = "requires an empty disposable SQL Server database"]
fn mixed_context_default_migrations_on_sql_server() {
    exercise_default_migrations(Some(test_connection_string().expect("SQL Server required")));
}

fn exercise_default_migrations(connection: Option<String>) {
    let root = temp_project_root();
    let fixture = exporter_fixture(&root);
    let manifest = fixture.join("Cargo.toml");
    let source = fixture.join("src/main.rs");
    let typed = include_str!("../../tests/fixtures/default_context.rs");
    let generate = |name: &str, source_code: &str| {
        fs::write(&source, source_code).unwrap();
        let output = run(
            vec![
                "cli".into(),
                "migration".into(),
                "add".into(),
                name.into(),
                "--snapshot-bin".into(),
                "fixture-app".into(),
                "--manifest-path".into(),
                manifest.to_str().unwrap().into(),
            ],
            &root,
        )
        .unwrap();
        let path = PathBuf::from(
            output
                .lines()
                .find_map(|line| line.strip_prefix("Path: "))
                .unwrap(),
        );
        let snapshot = read_model_snapshot(&path.join("model_snapshot.json")).unwrap();
        let schema = snapshot.schema("defaults_test").unwrap();
        let active = |table| schema.table(table).unwrap().column("active").unwrap();
        assert_eq!(active("accounts"), active("profiles"));
        if let Some(url) = &connection {
            run(
                vec![
                    "cli".into(),
                    "database".into(),
                    "update".into(),
                    "--execute".into(),
                    "--connection-string".into(),
                    url.clone(),
                ],
                &root,
            )
            .unwrap();
        }
        (path, snapshot)
    };
    let check_sql = |sql: String| {
        if let Some(url) = &connection {
            execute_database_script(url, sql, "default regression check").unwrap();
        }
    };
    let (initial, current) = generate("CreateAccounts", typed);
    let initial_sql = fs::read_to_string(initial.join("up.sql")).unwrap();
    assert_eq!(
        initial_sql
            .matches("[active] bit NOT NULL DEFAULT 1")
            .count(),
        2
    );
    check_sql(
        "INSERT INTO defaults_test.accounts(id) VALUES (1);
               INSERT INTO defaults_test.profiles(id) VALUES (1);
         DECLARE @constraint nvarchar(517);
         SELECT @constraint = QUOTENAME('defaults_test') + '.' + QUOTENAME(name)
         FROM sys.default_constraints WHERE parent_object_id = OBJECT_ID('defaults_test.profiles');
         EXEC sp_rename @constraint, N'DF_Profile]Active', 'OBJECT';"
            .into(),
    );

    // Exported with the v0.2.0-rc.3 CLI consumer using unsafe_default_sql = "1"
    // on Account and has_default(true) on the externally mapped bool.
    let original = ModelSnapshot::from_json(include_str!(
        "../../tests/fixtures/default_context_rc3.json"
    ))
    .unwrap();
    let mut changed_write_policy = current.clone();
    for schema in &mut changed_write_policy.schemas {
        for table in &mut schema.tables {
            for col in &mut table.columns {
                if col.name == "active" {
                    col.insertable = false;
                }
            }
        }
    }
    assert!(
        build_migration_plan(Some(&current), Some(&changed_write_policy))
            .unwrap()
            .unwrap()
            .operations
            .is_empty()
    );

    let plan = build_migration_plan(Some(&original), Some(&current))
        .unwrap()
        .unwrap();
    assert!(plan.operations.is_empty());

    let removed = typed
        .replace("#[orm(has_default = true)]", "")
        .replace(".has_default(true)", "");
    let (without, _) = generate("RemoveActiveDefault", &removed);
    let remove_sql = fs::read_to_string(without.join("up.sql")).unwrap();
    assert_eq!(
        remove_sql.matches("FROM sys.default_constraints").count(),
        2
    );
    assert!(!remove_sql.contains(" ADD DEFAULT ") && !remove_sql.contains(" ALTER COLUMN "));
    check_sql(
        "IF EXISTS (SELECT 1 FROM sys.default_constraints WHERE parent_object_id IN
               (OBJECT_ID('defaults_test.accounts'), OBJECT_ID('defaults_test.profiles')))
               THROW 51000, 'Expected defaults to be removed', 1;"
            .into(),
    );

    let (added, _) = generate("AddActiveDefault", typed);
    let changed = typed
        .replace("has_default = true", "has_default = false")
        .replace("has_default(true)", "has_default(false)");
    let (updated, _) = generate("ChangeActiveDefault", &changed);
    let forward = fs::read_to_string(updated.join("up.sql")).unwrap();
    let reverse = fs::read_to_string(updated.join("down.sql")).unwrap();
    for table in ["accounts", "profiles"] {
        let table = format!("[defaults_test].[{table}]");
        assert!(forward.contains(&format!("ALTER TABLE {table} ADD DEFAULT 0 FOR [active]")));
        assert!(reverse.contains(&format!("ALTER TABLE {table} ADD DEFAULT 1 FOR [active]")));
        check_sql(format!(
            "INSERT INTO {table}(id) VALUES (2);
            IF NOT EXISTS (SELECT 1 FROM {table} WHERE id = 1 AND active = 1)
            OR NOT EXISTS (SELECT 1 FROM {table} WHERE id = 2 AND active = 0)
            THROW 51001, 'Expected only new rows to use the changed default', 1;"
        ));
    }
    if let Some(url) = &connection {
        run(
            vec![
                "cli".into(),
                "database".into(),
                "downgrade".into(),
                "--execute".into(),
                "--target".into(),
                added.file_name().unwrap().to_str().unwrap().into(),
                "--connection-string".into(),
                url.clone(),
            ],
            &root,
        )
        .unwrap();
        for table in ["accounts", "profiles"] {
            let table = format!("[defaults_test].[{table}]");
            check_sql(format!(
                "INSERT INTO {table}(id) VALUES (3);
                IF NOT EXISTS (SELECT 1 FROM {table} WHERE id = 3 AND active = 1)
                THROW 51002, 'Expected rollback to restore the default', 1;"
            ));
        }
    }
    fs::remove_dir_all(root).unwrap();
}
