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
