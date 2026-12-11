//! Offline description of the statements used to materialize a read query.
use super::*;
use sql_orm_query::CompiledQuery;

/// Select the materialization terminal, including its root window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryTerminal {
    All,
    First,
}

impl QueryTerminal {
    pub(super) fn first(self) -> bool {
        self == Self::First
    }
}

/// SQL and parameter types in placeholder order. Bound values are discarded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectedStatement {
    pub sql: String,
    /// Entry zero describes @P1. None denotes an untyped NULL.
    pub parameter_types: Vec<Option<SqlServerType>>,
}

impl From<CompiledQuery> for InspectedStatement {
    fn from(query: CompiledQuery) -> Self {
        Self {
            sql: query.sql,
            parameter_types: query.params.iter().map(parameter_type).collect(),
        }
    }
}

fn parameter_type(value: &SqlValue) -> Option<SqlServerType> {
    Some(match value {
        SqlValue::Null => return None,
        SqlValue::TypedNull(ty) => *ty,
        SqlValue::Bool(_) => SqlServerType::Bit,
        SqlValue::I32(_) => SqlServerType::Int,
        SqlValue::I64(_) => SqlServerType::BigInt,
        SqlValue::F64(_) => SqlServerType::Float,
        SqlValue::String(_) => SqlServerType::NVarChar,
        SqlValue::Bytes(_) => SqlServerType::VarBinary,
        SqlValue::Uuid(_) => SqlServerType::UniqueIdentifier,
        SqlValue::Decimal(_) => SqlServerType::Decimal,
        SqlValue::Date(_) => SqlServerType::Date,
        SqlValue::Time(_) => SqlServerType::Time,
        SqlValue::DateTime(_) => SqlServerType::DateTime2,
        SqlValue::DateTimeOffset(_) => SqlServerType::DateTimeOffset,
    })
}

/// A split read that runs once per nonempty chunk of parent identities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchInspection {
    pub navigation: &'static str,
    pub parent_key: &'static str,
    pub max_parent_keys: usize,
    /// Template for a single parent key. The final IN list expands at execution.
    /// Its last parameter type comes from the mapped parent primary key.
    pub one_key: InspectedStatement,
    pub children: Vec<BatchInspection>,
}

/// The root statement runs first. Split reads depend on keys returned at the previous level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryInspection {
    pub root: InspectedStatement,
    pub batches: Vec<BatchInspection>,
}

impl QueryInspection {
    pub(super) fn single(root: CompiledQuery) -> Self {
        Self {
            root: root.into(),
            batches: Vec::new(),
        }
    }
}

impl<E: Entity + SoftDeleteEntity + TenantScopedEntity> DbSetQuery<E> {
    /// Inspect all/first with the same full-entity projection checks as execution.
    pub fn inspect(&self, terminal: QueryTerminal) -> Result<QueryInspection, OrmError> {
        validate_entity_projection::<E>(&self.select_query)?;
        self.inspect_as(terminal)
    }

    /// Inspect all_as/first_as, including partial DTO projections.
    pub fn inspect_as(&self, terminal: QueryTerminal) -> Result<QueryInspection, OrmError> {
        Ok(QueryInspection::single(self.compile_rows(
            &self.effective_select_query()?,
            terminal.first(),
        )?))
    }
}

impl<E: Entity> DbSetGroupedQuery<E> {
    pub fn inspect(&self, terminal: QueryTerminal) -> Result<QueryInspection, OrmError> {
        let mut query = self.clone();
        Ok(QueryInspection::single(query.compile_group_rows(terminal)?))
    }
}

impl<E, J> DbSetQueryIncludeOne<E, J>
where
    E: Entity + SoftDeleteEntity + TenantScopedEntity,
    J: Entity + SoftDeleteEntity + TenantScopedEntity,
{
    pub fn inspect(&self, terminal: QueryTerminal) -> Result<QueryInspection, OrmError> {
        Ok(QueryInspection::single(self.query.compile_rows(
            &self.effective_select_query()?,
            terminal.first(),
        )?))
    }
}
