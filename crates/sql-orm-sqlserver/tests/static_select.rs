#![cfg(feature = "static-sql")]

use sql_orm_sqlserver::static_sql::{DiagnosticKind, analyze};

#[test]
fn sql001_keeps_original_text_and_utf8_byte_ranges() {
    let sql = "/* Bogotá */ SELECT u.[apellído], 'O''Brien @P9' AS [label], @P1\r\n\
               FROM [ventas].[user]]data] AS u -- @P8\n\
               LEFT JOIN dbo.orders AS o ON o.user_id = u.id AND o.id > @P1\n\
               WHERE u.id = @P2;";
    let result = analyze(sql, 2).unwrap();
    assert_eq!(result.sql, sql);
    let slice = |ranges: Vec<std::ops::Range<usize>>| {
        ranges.into_iter().map(|r| &sql[r]).collect::<Vec<_>>()
    };
    assert_eq!(
        slice(result.projections),
        ["u.[apellído]", "'O''Brien @P9' AS [label]", "@P1"]
    );
    assert_eq!(
        slice(result.sources),
        ["[ventas].[user]]data] AS u", "dbo.orders AS o"]
    );
    assert_eq!(slice(result.parameters), ["@P1", "@P1", "@P2"]);
}

#[test]
fn sql001_accepts_join_forms_and_ignores_quoted_parameter_text() {
    for join in ["JOIN", "INNER JOIN", "LEFT JOIN", "LEFT OUTER JOIN"] {
        let sql = format!("SELECT * FROM dbo.users AS u {join} [orders] AS o ON o.id = u.id");
        analyze(&sql, 0).unwrap();
    }
    analyze(
        "SELECT N'café @P4', [@P5], @P2, @P1, @P2 FROM [t]; -- @P7",
        2,
    )
    .unwrap();
}

#[test]
fn sql001_reports_syntax_at_the_original_token_or_eof() {
    for (sql, at) in [
        ("SELECT , FROM orders", ","),
        ("SELECT id FROM", ""),
        ("SELECT id FROM t LEFT JOIN x WHERE t.id = x.id", "WHERE"),
        ("SELECT id FROM t WHERE id =", ""),
        ("SELECT 'café' AS FROM", "FROM"),
    ] {
        let error = analyze(sql, 0).unwrap_err();
        assert_eq!(error.kind, DiagnosticKind::Syntax, "{sql}: {error:?}");
        assert_eq!(&sql[error.range], at);
    }
    for sql in [
        "SELECT 'incomplete",
        "SELECT [incomplete",
        "SELECT 1 /* incomplete",
    ] {
        let error = analyze(sql, 0).unwrap_err();
        assert_eq!(error.kind, DiagnosticKind::Syntax);
        assert!(sql.get(error.range).is_some());
    }
}

#[test]
fn sql001_distinguishes_unsupported_sql_and_parameter_errors() {
    for sql in [
        "UPDATE t SET id = 1",
        "SELECT count(*) FROM t",
        "SELECT id FROM t WHERE id IS NULL",
        "SELECT 1 -- first line\r SELECT 2",
        "SELECT 1 /* outer /* inner */ comment */",
        "SELECT id FROM (SELECT id FROM t) AS x",
        "SELECT id INTO other FROM t",
        "SELECT TOP (1) id FROM t",
        "SELECT 1; SELECT 2",
        "WITH a AS (SELECT 1 AS n) SELECT n FROM a",
        "SELECT id FROM t ORDER BY id",
        "SELECT id FROM t UNION SELECT id FROM u",
    ] {
        assert_eq!(
            analyze(sql, 0).unwrap_err().kind,
            DiagnosticKind::Unsupported,
            "{sql}"
        );
    }
    for (sql, count) in [
        ("SELECT @P0", 1),
        ("SELECT @P1, @P3", 2),
        ("SELECT @P1", 0),
        ("SELECT 1", 1),
        ("SELECT @P999999999999999999999999999999", 1),
    ] {
        assert_eq!(
            analyze(sql, count).unwrap_err().kind,
            DiagnosticKind::Parameters,
            "{sql}"
        );
    }
}

#[test]
fn sql001_arity_points_to_the_unbound_reference_or_end_of_input() {
    for (sql, supplied, at) in [
        ("SELECT @P3, @P1", 2, "@P3"),
        ("SELECT @P2, @P1", 1, "@P2"),
        ("SELECT @P1", 2, ""),
    ] {
        let error = analyze(sql, supplied).unwrap_err();
        assert_eq!(error.kind, DiagnosticKind::Parameters);
        assert_eq!(&sql[error.range], at);
    }
}

const CATALOG_JSON: &str = include_str!("fixtures/static_catalog/model_snapshot.json");

#[test]
fn sql002_resolves_scoped_columns_and_left_join_nullability() {
    use sql_orm_core::SqlServerType::{BigInt, NVarChar};
    use sql_orm_sqlserver::static_sql::Catalog;
    let catalog = Catalog::from_json(CATALOG_JSON).unwrap();
    let sql = "SELECT o.id, o.customer_id, c.[apellído] AS [family], @P1 AS p
               FROM orders AS o LEFT JOIN sales.customers AS c ON c.id = o.customer_id
               WHERE c.id = @P1";
    let result = catalog.check(sql, 1, "sales").unwrap();
    let fields: Vec<_> = result
        .columns
        .iter()
        .map(|c| (c.name.as_deref(), c.sql_type, c.nullable))
        .collect();
    assert_eq!(
        fields,
        [
            (Some("id"), Some(BigInt), Some(false)),
            (Some("customer_id"), Some(BigInt), Some(true)),
            (Some("family"), Some(NVarChar), Some(true)),
            (Some("p"), None, None),
        ]
    );
    assert_eq!(result.catalog_fingerprint, catalog.fingerprint());
    let star = catalog
        .check("SELECT * FROM sales.customers", 0, "dbo")
        .unwrap();
    assert_eq!(star.columns.len(), 2);
    assert_eq!(star.columns[1].nullable, Some(false));
}

#[test]
fn sql002_catalog_errors_identify_the_original_reference() {
    use sql_orm_sqlserver::static_sql::Catalog;
    let catalog = Catalog::from_json(CATALOG_JSON).unwrap();
    for (sql, reference, reason) in [
        (
            "SELECT * FROM archive_schema.orders",
            "archive_schema.orders",
            "absent from snapshot",
        ),
        ("SELECT * FROM orders", "orders", "absent from snapshot"),
        (
            "SELECT 'é', c.typo FROM sales.customers AS c",
            "c.typo",
            "unknown column",
        ),
        (
            "SELECT id FROM sales.orders AS o JOIN sales.customers AS c ON c.id = o.id",
            "id",
            "ambiguous",
        ),
        (
            "SELECT orders.id FROM sales.orders AS o",
            "orders.id",
            "unknown column",
        ),
        (
            "SELECT * FROM sales.orders AS o JOIN sales.orders AS p ON q.id = p.id JOIN sales.orders AS q ON q.id = o.id",
            "q.id",
            "unknown column",
        ),
        (
            "SELECT * FROM sales.orders AS o JOIN sales.customers AS o ON o.id = o.id",
            "sales.customers",
            "duplicate source",
        ),
        (
            "SELECT * FROM sales.orders WHERE typo = 1",
            "typo",
            "unknown column",
        ),
    ] {
        let error = catalog.check(sql, 0, "dbo").unwrap_err();
        assert_eq!(error.kind, DiagnosticKind::Catalog);
        assert!(error.message.contains(reason), "{error:?}");
        assert_eq!(&sql[error.range], reference);
    }
    assert_eq!(
        catalog.check("SELECT ,", 0, "dbo").unwrap_err().kind,
        DiagnosticKind::Syntax
    );
}

#[test]
fn sql002_respects_escaped_names_self_joins_and_snapshot_content() {
    use sql_orm_sqlserver::static_sql::Catalog;
    let edited = CATALOG_JSON.replace("apellído", "family]name");
    let catalog = Catalog::from_json(&edited).unwrap();
    assert_ne!(
        catalog.fingerprint(),
        Catalog::from_json(CATALOG_JSON).unwrap().fingerprint()
    );
    let query = "SELECT b.[family]]name] AS [renamed] FROM sales.customers AS a
                 INNER JOIN sales.customers AS b ON a.id = b.id";
    let checked = catalog.check(query, 0, "dbo").unwrap();
    assert_eq!(checked.columns[0].name.as_deref(), Some("renamed"));
    assert_eq!(checked.columns[0].nullable, Some(false));
}

#[test]
fn sql002_literal_metadata_preserves_unknown_parameter_types() {
    use sql_orm_core::SqlServerType::{Custom, Decimal, Int, NVarChar};
    use sql_orm_sqlserver::static_sql::Catalog;
    let catalog = Catalog::from_json(CATALOG_JSON).unwrap();
    let query = "SELECT 0, 2147483648, 'text', N'text', NULL, @P1";
    let columns = catalog.check(query, 1, "dbo").unwrap().columns;
    assert_eq!(
        columns
            .iter()
            .map(|c| (c.sql_type, c.nullable))
            .collect::<Vec<_>>(),
        [
            (Some(Int), Some(false)),
            (Some(Decimal), Some(false)),
            (Some(Custom("varchar")), Some(false)),
            (Some(NVarChar), Some(false)),
            (None, Some(true)),
            (None, None),
        ]
    );
    assert!(catalog.check("SELECT *", 0, "dbo").is_err());
    let duplicate = CATALOG_JSON.replace("customer_id", "id");
    assert!(Catalog::from_json(&duplicate).is_err());
}
