//! Capture an offline read catalog without executing the described SELECT.
use sql_orm_core::{OrmError, Row, SqlServerType, SqlValue};
use sql_orm_migrate::{ColumnSnapshot, ModelSnapshot, SchemaSnapshot, TableSnapshot};
use sql_orm_query::CompiledQuery;
use sql_orm_tiberius::MssqlConnection;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Command {
    Describe(Vec<(String, String)>),
    Check(PathBuf),
}

pub(super) fn parse(args: &[String]) -> Result<Command, String> {
    match args {
        [action, path] if action == "check" => Ok(Command::Check(path.into())),
        [action, names @ ..] if action == "describe" && !names.is_empty() => {
            let names = names
                .iter()
                .map(|name| {
                    let (schema, table) = name.split_once('.').ok_or("expected schema.object")?;
                    if table.contains('.') || schema.is_empty() || table.is_empty() {
                        return Err("expected schema.object");
                    }
                    Ok((schema.to_owned(), table.to_owned()))
                })
                .collect::<Result<_, _>>()?;
            Ok(Command::Describe(names))
        }
        _ => {
            Err("usage: catalog describe <schema.object>... | catalog check <catalog.json>".into())
        }
    }
}

pub(super) fn run(command: Command, root: &Path) -> Result<String, String> {
    let (names, expected) = match command {
        Command::Describe(names) => (names, None),
        Command::Check(path) => {
            let data = std::fs::read_to_string(root.join(path))
                .map_err(|_| "cannot read offline catalog")?;
            let model = ModelSnapshot::from_json(&data).map_err(|_| "invalid offline catalog")?;
            let names = model
                .schemas
                .iter()
                .flat_map(|s| s.tables.iter().map(|t| (s.name.clone(), t.name.clone())))
                .collect();
            (names, Some(model))
        }
    };
    if names.is_empty() {
        return Err("offline catalog contains no objects".into());
    }
    let url = std::env::var("DATABASE_URL").map_err(|_| "catalog command requires DATABASE_URL")?;
    let runtime = tokio::runtime::Runtime::new().map_err(|_| "cannot start catalog runtime")?;
    let actual = runtime.block_on(describe(&url, names))?;
    if let Some(expected) = expected {
        if actual != expected {
            return Err(
                "external catalog changed; refresh with catalog describe and review the diff"
                    .into(),
            );
        }
        Ok("External catalog matches.".into())
    } else {
        actual
            .to_json_pretty()
            .map_err(|_| "cannot serialize catalog".into())
    }
}

async fn describe(url: &str, names: Vec<(String, String)>) -> Result<ModelSnapshot, String> {
    let mut conn = MssqlConnection::connect(url)
        .await
        .map_err(|_| "catalog connection failed")?;
    let mut schemas = BTreeMap::<String, BTreeMap<String, TableSnapshot>>::new();
    for (schema, name) in names {
        let tables = schemas.entry(schema.clone()).or_default();
        if tables.contains_key(&name) {
            return Err("duplicate catalog object".into());
        }
        let quote = |s: &str| format!("[{}]", s.replace(']', "]]"));
        let stmt = format!("SELECT * FROM {}.{}", quote(&schema), quote(&name));
        let query = CompiledQuery::new(
            "SELECT name, is_nullable, system_type_id, CAST(max_length AS int) AS bytes,
                    CAST([precision] AS int) AS prec, CAST(scale AS int) AS scale
             FROM sys.dm_exec_describe_first_result_set(@P1, NULL, 0)
             WHERE is_hidden = 0 ORDER BY column_ordinal",
            vec![SqlValue::String(stmt)],
        );
        let columns = conn
            .fetch_all_with(query, |row| read_column(&row))
            .await
            .map_err(|_| "cannot describe external object or unsupported result type")?;
        if columns.is_empty() {
            return Err("external object has no describable columns".into());
        }
        tables.insert(
            name.clone(),
            TableSnapshot {
                name,
                columns,
                ..Default::default()
            },
        );
    }
    Ok(ModelSnapshot::new(
        schemas
            .into_iter()
            .map(|(schema, tables)| SchemaSnapshot::new(schema, tables.into_values().collect()))
            .collect(),
    ))
}

fn read_column(row: &impl Row) -> Result<ColumnSnapshot, OrmError> {
    let id: i32 = row.get_required_typed("system_type_id")?;
    let ty = match id {
        127 => SqlServerType::BigInt,
        56 => SqlServerType::Int,
        52 => SqlServerType::SmallInt,
        48 => SqlServerType::TinyInt,
        104 => SqlServerType::Bit,
        36 => SqlServerType::UniqueIdentifier,
        40 => SqlServerType::Date,
        41 => SqlServerType::Time,
        42 => SqlServerType::DateTime2,
        43 => SqlServerType::DateTimeOffset,
        106 | 108 => SqlServerType::Decimal,
        62 => SqlServerType::Float,
        60 => SqlServerType::Money,
        231 => SqlServerType::NVarChar,
        165 => SqlServerType::VarBinary,
        189 => SqlServerType::RowVersion,
        _ => return Err(OrmError::mapping("unsupported external column type")),
    };
    let bytes: i32 = row.get_required_typed("bytes")?;
    let len = match ty {
        SqlServerType::NVarChar if bytes >= 0 => Some(bytes as u32 / 2),
        SqlServerType::VarBinary if bytes >= 0 => Some(bytes as u32),
        _ => None,
    };
    let prec: i32 = row.get_required_typed("prec")?;
    let scale: i32 = row.get_required_typed("scale")?;
    Ok(ColumnSnapshot::new(
        row.get_required_typed::<String>("name")?,
        ty,
        row.get_required_typed("is_nullable")?,
        false,
        None,
        None,
        None,
        ty == SqlServerType::RowVersion,
        false,
        false,
        len,
        Some(prec as u8),
        Some(scale as u8),
    ))
}
