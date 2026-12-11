//! Read sets for domain models mapped by infrastructure.
use crate::{
    DbSet, DbSetQuery, SharedConnection, SoftDeleteEntity, TenantScopedEntity,
    TrackingRegistryHandle,
};
use sql_orm_core::{
    DerivedMapping, EntityMapping, EntityMetadata, EntityPolicyMetadata, FromRow, MappingSource,
};
use sql_orm_query::SelectQuery;

/// Read policies declared by the mapping, independent of the domain model.
pub trait MappingReadPolicies: EntityMapping {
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
