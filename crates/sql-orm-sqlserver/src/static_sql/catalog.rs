//! Name resolution against an explicit, consumer-owned migration snapshot.
use super::{Diagnostic, DiagnosticKind, Name, Operand, StaticSelect, parse};
use sql_orm_core::{OrmError, SqlServerType};
use sql_orm_migrate::{ColumnSnapshot, ModelSnapshot, TableSnapshot, checksum_hex};
use std::{collections::BTreeSet, ops::Range};

pub struct Catalog {
    model: ModelSnapshot,
    fingerprint: String,
}

#[derive(Debug)]
pub struct CheckedSelect<'a> {
    pub select: StaticSelect<'a>,
    pub columns: Vec<CheckedColumn>,
    pub catalog_fingerprint: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CheckedColumn {
    pub name: Option<String>,
    /// None for an untyped NULL or an unbound Rust parameter.
    pub sql_type: Option<SqlServerType>,
    /// None when the parameter's nullability is unknown.
    pub nullable: Option<bool>,
}

impl Catalog {
    /// Load the exact JSON bytes supplied by the consumer, normally via include_str!.
    pub fn from_json(json: &str) -> Result<Self, OrmError> {
        let model = ModelSnapshot::from_json(json)?;
        let mut schemas = BTreeSet::new();
        for schema in &model.schemas {
            if !schemas.insert(&schema.name) {
                return Err(OrmError::compile(format!(
                    "duplicate schema '{}' in snapshot",
                    schema.name
                )));
            }
            let mut tables = BTreeSet::new();
            for table in &schema.tables {
                if !tables.insert(&table.name) {
                    return Err(OrmError::compile(format!(
                        "duplicate table '{}.{}' in snapshot",
                        schema.name, table.name
                    )));
                }
                let mut columns = BTreeSet::new();
                for column in &table.columns {
                    if !columns.insert(&column.name) {
                        return Err(OrmError::compile(format!(
                            "duplicate column '{}.{}.{}' in snapshot",
                            schema.name, table.name, column.name
                        )));
                    }
                }
            }
        }
        Ok(Self {
            model,
            fingerprint: checksum_hex(json.as_bytes()),
        })
    }

    /// FNV-1a of the input file, using the migration artifact checksum convention.
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub fn check<'a>(
        &self,
        sql: &'a str,
        supplied: usize,
        default_schema: &str,
    ) -> Result<CheckedSelect<'a>, Diagnostic> {
        let (select, bindings) = parse(sql, supplied)?;
        let mut sources = Vec::new();
        let mut names = BTreeSet::new();
        for (name, alias, outer) in &bindings.sources {
            let schema = name.qualifier.as_deref().unwrap_or(default_schema);
            let table = self
                .model
                .schema(schema)
                .and_then(|s| s.table(&name.value))
                .ok_or_else(|| {
                    error(
                        &name.range,
                        format!(
                            "object '{schema}.{}' is absent from snapshot {}",
                            name.value, self.fingerprint
                        ),
                    )
                })?;
            let binding = alias.as_ref().unwrap_or(&name.value);
            if !names.insert(binding) {
                return Err(error(
                    &name.range,
                    format!("duplicate source name '{binding}'; use distinct table aliases"),
                ));
            }
            sources.push(Source {
                binding,
                table,
                outer: *outer,
            });
        }
        for (name, visible) in &bindings.predicates {
            resolve(name, &sources[..*visible])?;
        }
        let mut columns = Vec::new();
        for ((operand, alias), range) in bindings.projections.iter().zip(&select.projections) {
            match operand {
                Operand::Star => {
                    if sources.is_empty() {
                        return Err(error(range, "SELECT * requires a catalogued source"));
                    }
                    for source in &sources {
                        columns.extend(source.table.columns.iter().map(|col| source.column(col)));
                    }
                }
                Operand::Column(name) => {
                    let mut column = resolve(name, &sources)?;
                    if alias.is_some() {
                        column.name.clone_from(alias);
                    }
                    columns.push(column);
                }
                Operand::Literal(span) => {
                    let raw = &sql[span.clone()];
                    let (sql_type, nullable) = literal_type(raw);
                    columns.push(CheckedColumn {
                        name: alias.clone(),
                        sql_type,
                        nullable,
                    });
                }
            }
        }
        Ok(CheckedSelect {
            select,
            columns,
            catalog_fingerprint: self.fingerprint.clone(),
        })
    }
}

struct Source<'a> {
    binding: &'a str,
    table: &'a TableSnapshot,
    outer: bool,
}

impl Source<'_> {
    fn column(&self, column: &ColumnSnapshot) -> CheckedColumn {
        CheckedColumn {
            name: Some(column.name.clone()),
            sql_type: Some(column.sql_type),
            nullable: Some(self.outer || column.nullable),
        }
    }
}

fn resolve(name: &Name, sources: &[Source<'_>]) -> Result<CheckedColumn, Diagnostic> {
    let mut matches = sources
        .iter()
        .filter(|source| name.qualifier.as_ref().is_none_or(|q| q == source.binding))
        .filter_map(|source| source.table.column(&name.value).map(|col| (source, col)));
    let Some((source, col)) = matches.next() else {
        let label = name
            .qualifier
            .as_ref()
            .map_or_else(|| name.value.clone(), |q| format!("{q}.{}", name.value));
        return Err(error(
            &name.range,
            format!("unknown column '{label}' in this query scope"),
        ));
    };
    if matches.next().is_some() {
        return Err(error(
            &name.range,
            format!(
                "ambiguous column '{}'; qualify it with its source",
                name.value
            ),
        ));
    }
    Ok(source.column(col))
}

fn literal_type(raw: &str) -> (Option<SqlServerType>, Option<bool>) {
    if raw.starts_with('@') {
        return (None, None);
    }
    if raw.eq_ignore_ascii_case("NULL") {
        return (None, Some(true));
    }
    let ty = if raw.starts_with('\'') {
        SqlServerType::Custom("varchar")
    } else if raw.starts_with(['N', 'n']) {
        SqlServerType::NVarChar
    } else if raw.parse::<i32>().is_ok() {
        SqlServerType::Int
    } else {
        SqlServerType::Decimal
    };
    (Some(ty), Some(false))
}

fn error(range: &Range<usize>, message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        kind: DiagnosticKind::Catalog,
        range: range.clone(),
        message: message.into(),
    }
}
