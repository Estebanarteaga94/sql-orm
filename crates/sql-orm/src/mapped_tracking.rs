//! Map-specific unit-of-work identity and scalar persistence contracts.
use crate::core::{
    ColumnValue, Entity, EntityMapping, EntityMetadata, FromRow, GraphEntity, MappingSource,
    OrmError, Row, SqlValue,
};
use crate::{
    AddedGraph, AuditEntity, DbSet, EntityPersist, EntityPersistMode, EntityPrimaryKey,
    LoadedPaths, MappedDbSet, MappingReadPolicies, PersistedKey, RelationshipMutationSource,
    RestoreCollection, SoftDeleteEntity, TenantScopedEntity, WritableMapping,
};
use std::ops::{Deref, DerefMut};

#[doc(hidden)]
pub trait TrackingMapping: WritableMapping {
    fn retain_references(model: &mut Self::Model, source: Self::Model);
    fn assign_fk(model: &mut Self::Model, value: &ColumnValue) -> Result<(), OrmError>;
    fn model_values(value: &Self::Model) -> Vec<ColumnValue>;
}

/// The tracked value belongs to a particular mapping, even for a shared domain type.
pub struct MappedRecord<M: EntityMapping>(pub M::Model);

impl<M: EntityMapping> Deref for MappedRecord<M> {
    type Target = M::Model;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl<M: EntityMapping> DerefMut for MappedRecord<M> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl<M: EntityMapping> Clone for MappedRecord<M>
where
    M::Model: Clone,
{
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<M: EntityMapping> Entity for MappedRecord<M> {
    fn metadata() -> &'static EntityMetadata {
        M::metadata()
    }
}
impl<M: EntityMapping> FromRow for MappedRecord<M> {
    fn from_row<R: Row>(row: &R) -> Result<Self, OrmError> {
        M::from_row(row).map(Self)
    }
}
impl<M: WritableMapping> AuditEntity for MappedRecord<M> {
    fn audit_policy() -> Option<crate::core::EntityPolicyMetadata> {
        M::audit_policy()
    }
}
impl<M: MappingReadPolicies> TenantScopedEntity for MappedRecord<M> {
    fn tenant_policy() -> Option<crate::core::EntityPolicyMetadata> {
        M::tenant_policy()
    }
}
impl<M: MappingReadPolicies> SoftDeleteEntity for MappedRecord<M> {
    fn soft_delete_policy() -> Option<crate::core::EntityPolicyMetadata> {
        M::soft_delete_policy()
    }
}

#[doc(hidden)]
pub trait TrackingSource: GraphEntity {
    type Record: Clone + EntityPrimaryKey;
    fn tracking_record(model: crate::core::QueryModel<Self>) -> Self::Record;
}
impl<E: EntityPrimaryKey + FromRow + Clone> TrackingSource for E {
    type Record = E;
    fn tracking_record(model: E) -> E {
        model
    }
}
impl<M: TrackingMapping> TrackingSource for MappingSource<M>
where
    M::Model: Clone,
{
    type Record = MappedRecord<M>;
    fn tracking_record(model: M::Model) -> Self::Record {
        MappedRecord(model)
    }
}

impl<M: TrackingMapping> EntityPrimaryKey for MappedRecord<M> {
    fn primary_key_value(&self) -> Result<SqlValue, OrmError> {
        let [col] = M::metadata().primary_key.columns else {
            return Err(OrmError::compile(
                "mapped graph requires a single primary key",
            ));
        };
        M::column_value(&self.0, col)
    }
    fn persisted_key(&self) -> Result<PersistedKey, OrmError> {
        let keys = M::metadata()
            .primary_key
            .columns
            .iter()
            .map(|k| Ok(ColumnValue::new(k, M::column_value(&self.0, k)?)))
            .collect::<Result<Vec<_>, OrmError>>()?;
        PersistedKey::from_named::<Self>(keys)
    }
}

struct ModelValues(Vec<ColumnValue>);
impl Row for ModelValues {
    fn try_get(&self, column: &str) -> Result<Option<SqlValue>, OrmError> {
        Ok(self
            .0
            .iter()
            .find(|v| v.column_name == column)
            .map(|v| v.value.clone()))
    }
}

impl<M: TrackingMapping> EntityPersist for MappedRecord<M> {
    fn retain_insert_references(&mut self, source: Self) {
        M::retain_references(&mut self.0, source.0);
    }
    fn retain_loaded_navigations(&mut self, source: Self) {
        M::retain_references(&mut self.0, source.0);
    }
    fn graph_column(&self, column: &'static str) -> Result<SqlValue, OrmError> {
        M::column_value(&self.0, column)
    }
    fn bind_new_collection_fk(&mut self, field: &ColumnValue) -> Result<(), OrmError> {
        let current = M::column_value(&self.0, field.column_name)?;
        if current == field.value {
            return Ok(());
        }
        if !current.is_null() && !matches!(current, SqlValue::I32(0) | SqlValue::I64(0)) {
            return Err(OrmError::compile(format!(
                "new dependent assigns a different value to {}",
                field.column_name
            )));
        }
        self.bind_collection_fk(field)
    }
    fn insert_values(&self) -> Vec<ColumnValue> {
        M::model_values(&self.0)
            .into_iter()
            .filter(|v| {
                M::metadata()
                    .column(v.column_name)
                    .is_some_and(|c| c.insertable)
            })
            .collect()
    }
    fn update_changes(&self) -> Vec<ColumnValue> {
        M::model_values(&self.0)
            .into_iter()
            .filter(|v| {
                M::metadata()
                    .column(v.column_name)
                    .is_some_and(|c| c.updatable)
            })
            .collect()
    }
    fn persist_mode(&self) -> Result<EntityPersistMode, OrmError> {
        let [key] = M::metadata().primary_key.columns else {
            return Ok(EntityPersistMode::NamedInsertOrUpdate(
                self.persisted_key()?,
            ));
        };
        let value = M::column_value(&self.0, key)?;
        if M::metadata().column(key).is_some_and(|c| {
            c.identity.is_some()
                || (!c.insertable && c.default_sql.is_some() && matches!(value, SqlValue::Uuid(_)))
        }) {
            if matches!(value, SqlValue::I64(0) | SqlValue::I32(0))
                || matches!(value, SqlValue::Uuid(id) if id.is_nil())
            {
                Ok(EntityPersistMode::Insert)
            } else {
                Ok(EntityPersistMode::Update(value))
            }
        } else {
            Ok(EntityPersistMode::InsertOrUpdate(value))
        }
    }
    fn concurrency_token(&self) -> Result<Option<SqlValue>, OrmError> {
        M::metadata()
            .rowversion_column()
            .map(|c| M::column_value(&self.0, c.column_name))
            .transpose()
    }
    fn bind_collection_fk(&mut self, value: &ColumnValue) -> Result<(), OrmError> {
        M::assign_fk(&mut self.0, value)
    }
    fn sync_persisted(&mut self, persisted: Self) {
        *self = persisted;
    }
}

impl<M: TrackingMapping> RelationshipMutationSource for MappedRecord<M> {
    const HAS_ADDED_COLLECTIONS: bool = true;
    fn stage_added_collections(
        &mut self,
        graph: &mut AddedGraph,
        id: usize,
    ) -> Result<Vec<RestoreCollection<Self>>, OrmError> {
        graph.stage_mapped_root(self, id)
    }
    fn merge_graph_edits(&mut self, original: &Self, canonical: Self) -> Result<(), OrmError> {
        let mut values = M::model_values(&self.0);
        let mut merged = false;
        for col in values.iter_mut().filter(|v| {
            M::metadata()
                .column(v.column_name)
                .is_some_and(|c| c.updatable)
        }) {
            let old = M::column_value(&original.0, col.column_name)?;
            let other = M::column_value(&canonical.0, col.column_name)?;
            if old == other || col.value == other {
                continue;
            }
            if old != col.value {
                return Err(OrmError::compile(format!(
                    "conflicting edits to column {} of the same tracked identity",
                    col.column_name
                )));
            }
            col.value = other;
            merged = true;
        }
        if merged {
            self.0 = M::from_row(&ModelValues(values))?;
        }
        Ok(())
    }
    fn stage_loaded_edits(
        &mut self,
        original: &mut Self,
        paths: &LoadedPaths,
        graph: &mut AddedGraph<'_>,
        id: usize,
    ) -> Result<Vec<RestoreCollection<Self>>, OrmError> {
        let mut restores = Vec::new();
        for nested in paths.children.values() {
            let edge = nested
                .mapped_edge
                .ok_or_else(|| OrmError::compile("missing mapped navigation writer"))?;
            let restore = edge(graph, id, self, original, nested)?;
            let restore: RestoreCollection<Self> = Box::new(move |parent| restore(parent));
            restores.push(restore);
        }
        Ok(restores)
    }
}

// A context can contain read-only maps and models without Clone. Resolve the
// writable adapter at its concrete field type when deriving the context.
#[doc(hidden)]
pub trait RegisterMappedSet {
    fn register_mapped(self, sets: &mut crate::tracking_sets::TrackingSets);
}
impl<M: MappingReadPolicies> RegisterMappedSet for &&MappedDbSet<M> {
    fn register_mapped(self, sets: &mut crate::tracking_sets::TrackingSets) {
        sets.mapping::<M>();
    }
}
impl<M: TrackingMapping> RegisterMappedSet for &MappedDbSet<M>
where
    M::Model: Clone,
{
    fn register_mapped(self, sets: &mut crate::tracking_sets::TrackingSets) {
        sets.mapping::<M>();
        sets.push(DbSet::<MappedRecord<M>>::with_tracking_registry(
            self.shared_connection(),
            self.tracking_registry(),
        ));
    }
}

impl<M: TrackingMapping> MappedDbSet<M>
where
    M::Model: Clone,
{
    /// Stages an aggregate and its configured inverse fields for the next save.
    pub fn add_tracked(&self, model: M::Model) -> crate::Tracked<MappedRecord<M>> {
        DbSet::<MappedRecord<M>>::with_tracking_registry(
            self.shared_connection(),
            self.tracking_registry(),
        )
        .add_tracked(MappedRecord(model))
    }
}
