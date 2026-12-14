//! Context sets for domain models mapped by infrastructure.
use crate::{
    DbSet, DbSetQuery, SharedConnection, SoftDeleteEntity, TenantScopedEntity,
    TrackingRegistryHandle,
};
use sql_orm_core::{ColumnMetadata, ColumnValue, OrmError, SqlTypeMapping, SqlValue};
use sql_orm_core::{
    DerivedMapping, EntityMapping, EntityMetadata, EntityPolicyMetadata, FromRow, MappingSource,
};
use sql_orm_query::SelectQuery;

/// Read policies declared by the mapping, independent of the domain model.
pub trait MappingReadPolicies: EntityMapping {
    #[doc(hidden)]
    fn register_added_edges(_graph: &mut crate::AddedGraph) {}
    fn tenant_policy() -> Option<EntityPolicyMetadata> {
        None
    }
    fn soft_delete_policy() -> Option<EntityPolicyMetadata> {
        None
    }
}

impl<E: FromRow + SoftDeleteEntity + TenantScopedEntity> MappingReadPolicies for DerivedMapping<E> {
    fn tenant_policy() -> Option<EntityPolicyMetadata> {
        E::tenant_policy()
    }
    fn soft_delete_policy() -> Option<EntityPolicyMetadata> {
        E::soft_delete_policy()
    }
}

impl<M: MappingReadPolicies> SoftDeleteEntity for MappingSource<M> {
    fn soft_delete_policy() -> Option<EntityPolicyMetadata> {
        M::soft_delete_policy()
    }
}
impl<M: MappingReadPolicies> TenantScopedEntity for MappingSource<M> {
    fn tenant_policy() -> Option<EntityPolicyMetadata> {
        M::tenant_policy()
    }
}

/// A context set whose full-row queries return the external mapping's model.
pub struct MappedDbSet<M: MappingReadPolicies>(DbSet<MappingSource<M>>);

impl<M: MappingReadPolicies> MappedDbSet<M> {
    #[doc(hidden)]
    pub fn with_tracking_registry(
        connection: SharedConnection,
        registry: TrackingRegistryHandle,
    ) -> Self {
        Self(DbSet::with_tracking_registry(connection, registry))
    }

    pub fn entity_metadata(&self) -> &'static EntityMetadata {
        M::metadata()
    }

    pub fn query(&self) -> DbSetQuery<MappingSource<M>> {
        self.0.query()
    }

    pub fn query_with(&self, query: SelectQuery) -> DbSetQuery<MappingSource<M>> {
        self.0.query_with(query)
    }

    #[doc(hidden)]
    pub fn shared_connection(&self) -> SharedConnection {
        self.0.shared_connection()
    }

    #[doc(hidden)]
    pub fn tracking_registry(&self) -> TrackingRegistryHandle {
        self.0.tracking_registry()
    }
}

/// Scalar values supplied by a domain model, keyed by physical column name.
pub trait WritableMapping: MappingReadPolicies {
    fn column_value(model: &Self::Model, column: &'static str) -> Result<SqlValue, OrmError>;
    fn audit_policy() -> Option<EntityPolicyMetadata> {
        None
    }
}

impl<M: WritableMapping> crate::AuditEntity for MappingSource<M> {
    fn audit_policy() -> Option<EntityPolicyMetadata> {
        M::audit_policy()
    }
}

impl<M: WritableMapping> MappedDbSet<M> {
    fn values(
        model: &M::Model,
        include: impl Fn(&ColumnMetadata) -> bool,
    ) -> Result<Vec<ColumnValue>, OrmError> {
        let policies = Self::policy_columns();
        M::metadata()
            .columns
            .iter()
            .filter(|c| include(c) && !policies.clone().any(|p| p.column_name == c.column_name))
            .map(|c| {
                Ok(ColumnValue::new(
                    c.column_name,
                    M::column_value(model, c.column_name)?,
                ))
            })
            .collect()
    }

    /// Insert the mapped writable columns and return the server-generated values.
    pub async fn insert(&self, model: &M::Model) -> Result<M::Model, OrmError> {
        let values = Self::values(model, |c| c.insertable)?;
        self.insert_values(values).await
    }

    /// Insert only the columns declared by a scalar payload and return the materialized model.
    pub async fn insert_input<I: sql_orm_core::Insertable<MappingSource<M>>>(
        &self,
        input: I,
    ) -> Result<M::Model, OrmError> {
        sql_orm_core::payload::validate_fields(M::metadata(), input.mapped_input_fields())?;
        self.insert_values(input.values()).await
    }

    async fn insert_values(&self, values: Vec<ColumnValue>) -> Result<M::Model, OrmError> {
        let compiled = self.0.compile_insert_values(values)?;
        self.shared_connection()
            .atomic_write(async move |_, connection| {
                connection
                    .fetch_one_with(compiled, |row| M::from_row(&row))
                    .await?
                    .ok_or_else(|| OrmError::mapping("insert query did not return a row"))
            })
            .await
    }

    /// Update all writable columns by model key, checking its original rowversion if configured.
    pub async fn update(&self, model: &M::Model) -> Result<Option<M::Model>, OrmError> {
        let key = self
            .0
            .named_key_predicate(Self::values(model, |c| c.primary_key)?)?;
        let token = M::metadata()
            .rowversion_column()
            .map(|c| M::column_value(model, c.column_name))
            .transpose()?;
        self.update_values(key, Self::values(model, |c| c.updatable)?, token)
            .await
    }

    /// Apply the supplied scalar edits to a row identified by its simple key.
    pub async fn update_input<K, C>(&self, key: K, input: C) -> Result<Option<M::Model>, OrmError>
    where
        K: SqlTypeMapping,
        C: sql_orm_core::Changeset<MappingSource<M>>,
    {
        let [column] = M::metadata().primary_key.columns else {
            return Err(OrmError::compile(
                "update_input requires a single primary key; use update_input_by_key for a composite key",
            ));
        };
        self.update_input_by_key([ColumnValue::new(column, key.to_sql_value())], input)
            .await
    }

    /// Apply a partial update using every component of a named key.
    pub async fn update_input_by_key<C: sql_orm_core::Changeset<MappingSource<M>>>(
        &self,
        key: impl IntoIterator<Item = ColumnValue>,
        input: C,
    ) -> Result<Option<M::Model>, OrmError> {
        let key = self.0.named_key_predicate(key)?;
        sql_orm_core::payload::validate_fields(M::metadata(), input.mapped_input_fields())?;
        let changes = input.changes();
        if changes.is_empty() {
            return Err(OrmError::compile(
                "a mapped update requires at least one field to change",
            ));
        }
        let token = input.concurrency_token()?;
        if M::metadata().rowversion_column().is_some()
            && !matches!(&token, Some(SqlValue::Bytes(bytes)) if bytes.len() == 8)
        {
            return Err(OrmError::compile(
                "a mapped update requires the original rowversion",
            ));
        }
        self.validate_update_input(&changes)?;
        self.update_values(key, changes, token).await
    }

    fn policy_columns() -> impl Iterator<Item = &'static ColumnMetadata> + Clone {
        [
            M::tenant_policy(),
            M::audit_policy(),
            M::soft_delete_policy(),
        ]
        .into_iter()
        .flatten()
        .flat_map(|policy| policy.columns)
    }

    fn validate_update_input(&self, values: &[ColumnValue]) -> Result<(), OrmError> {
        let policies = Self::policy_columns();
        for value in values {
            if policies.clone().any(|p| p.column_name == value.column_name) {
                return Err(OrmError::compile(format!(
                    "column `{}` is managed by a policy",
                    value.column_name
                )));
            }
            if value.value.is_null()
                && M::metadata()
                    .column(value.column_name)
                    .is_some_and(|c| !c.nullable)
            {
                return Err(OrmError::compile(format!(
                    "column `{}` is not nullable",
                    value.column_name
                )));
            }
        }
        Ok(())
    }

    async fn update_values(
        &self,
        key: sql_orm_query::Predicate,
        changes: Vec<ColumnValue>,
        token: Option<SqlValue>,
    ) -> Result<Option<M::Model>, OrmError> {
        let versioned = token.is_some();
        let compiled = self.0.compile_update_values(key.clone(), changes, token)?;
        let updated = self
            .shared_connection()
            .atomic_write(async move |_, connection| {
                connection
                    .fetch_one_with(compiled, |row| M::from_row(&row))
                    .await
            })
            .await?;
        self.0
            .check_write_conflict(updated.is_some(), versioned, key)
            .await?;
        Ok(updated)
    }

    /// Delete by simple primary key using the normal delete policy.
    pub async fn delete<K: SqlTypeMapping>(&self, key: K) -> Result<bool, OrmError> {
        self.0.delete(key).await
    }
}
