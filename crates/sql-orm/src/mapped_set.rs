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
        let policies = [
            M::tenant_policy(),
            M::audit_policy(),
            M::soft_delete_policy(),
        ];
        M::metadata()
            .columns
            .iter()
            .filter(|c| {
                include(c)
                    && !policies.iter().flatten().any(|p| {
                        p.columns
                            .iter()
                            .any(|owned| owned.column_name == c.column_name)
                    })
            })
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
        let versioned = token.is_some();
        let compiled = self.0.compile_update_values(
            key.clone(),
            Self::values(model, |c| c.updatable)?,
            token,
        )?;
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
