//! Dispatches save phases in FK order across derived and externally mapped sets.
use crate::core::{EntityMetadata, FromRow, OrmError};
use crate::{
    AddedGraph, AuditEntity, DbSet, EntityPersist, EntityPrimaryKey, RelationshipCommand,
    RelationshipMutationSource, RelationshipReconciliationPlan, SharedConnection, SoftDeleteEntity,
    TenantScopedEntity, TrackingRegistryHandle,
};
use std::{future::Future, pin::Pin};

enum Phase {
    Insert,
    Relationship,
    Update,
    Delete,
}
type SaveFuture<'a> = Pin<Box<dyn Future<Output = Result<usize, OrmError>> + Send + 'a>>;

trait SaveSet: Send + Sync {
    fn metadata(&self) -> &'static EntityMetadata;
    fn validate(&self, entities: &[&EntityMetadata]) -> Result<(), OrmError>;
    fn register(&self, graph: &mut AddedGraph);
    fn collect(&self, graph: &mut AddedGraph) -> Result<(), OrmError>;
    fn guard(&self) -> Result<(), OrmError>;
    fn clear(&self);
    fn save<'a>(&'a self, phase: Phase, plan: &'a RelationshipReconciliationPlan)
    -> SaveFuture<'a>;
}
impl<E> SaveSet for DbSet<E>
where
    E: Clone
        + EntityPersist
        + EntityPrimaryKey
        + RelationshipMutationSource
        + FromRow
        + AuditEntity
        + TenantScopedEntity
        + SoftDeleteEntity,
{
    fn metadata(&self) -> &'static EntityMetadata {
        E::metadata()
    }
    fn validate(&self, entities: &[&EntityMetadata]) -> Result<(), OrmError> {
        self.validate_tracking_keys(entities)
    }
    fn register(&self, graph: &mut AddedGraph) {
        graph.register(self)
    }
    fn collect(&self, graph: &mut AddedGraph) -> Result<(), OrmError> {
        graph.collect_roots(self)
    }
    fn guard(&self) -> Result<(), OrmError> {
        self.reject_pending_unsupported_relationship_changes()
    }
    fn clear(&self) {
        self.clear_tracked_relationship_changes()
    }
    fn save<'a>(
        &'a self,
        phase: Phase,
        plan: &'a RelationshipReconciliationPlan,
    ) -> SaveFuture<'a> {
        Box::pin(async move {
            match phase {
                Phase::Insert => self.save_planned_inserts(plan).await,
                Phase::Relationship => self.save_reconciled_relationship_operations(plan).await,
                Phase::Update => self.save_tracked_modified().await,
                Phase::Delete => self.save_tracked_deleted().await,
            }
        })
    }
}

#[derive(Default)]
#[doc(hidden)]
pub struct TrackingSets {
    sets: Vec<Box<dyn SaveSet>>,
    mapped_edges: Vec<fn(&mut AddedGraph)>,
}
impl TrackingSets {
    pub(crate) fn mapping<M: crate::MappingReadPolicies>(&mut self) {
        self.mapped_edges.push(M::register_added_edges);
    }
    pub fn push<E>(&mut self, set: DbSet<E>)
    where
        E: Clone
            + EntityPersist
            + EntityPrimaryKey
            + RelationshipMutationSource
            + FromRow
            + AuditEntity
            + TenantScopedEntity
            + SoftDeleteEntity,
    {
        self.sets.push(Box::new(set));
    }
    fn entities(&self) -> Vec<&'static EntityMetadata> {
        self.sets.iter().map(|s| s.metadata()).collect()
    }
    pub fn validate(&self) -> Result<(), OrmError> {
        let entities = self.entities();
        for set in &self.sets {
            set.validate(&entities)?;
        }
        Ok(())
    }
    pub async fn save(
        &self,
        registry: TrackingRegistryHandle,
        connection: SharedConnection,
        commands: impl FnOnce(
            &[&'static EntityMetadata],
            &mut Vec<RelationshipCommand>,
        ) -> Result<(), OrmError>,
    ) -> Result<usize, OrmError> {
        let entities = self.entities();
        let order = crate::save_changes_operation_plan(&entities)?;
        let mut graph = AddedGraph::new(registry.clone(), &entities, connection);
        for edges in &self.mapped_edges {
            edges(&mut graph);
        }
        for set in &self.sets {
            set.register(&mut graph);
        }
        for set in &self.sets {
            set.collect(&mut graph)?;
        }
        let mut edits = graph.take_commands();
        commands(&entities, &mut edits)?;
        let mut plan = registry.reconcile_relationship_commands(&edits)?;
        for set in &self.sets {
            set.guard()?;
        }
        let mut count = 0;
        for &i in order.added_order() {
            count += self.sets[i].save(Phase::Insert, &plan).await?;
        }
        plan.finish_inserts();
        for &i in order.added_order() {
            count += self.sets[i].save(Phase::Relationship, &plan).await?;
        }
        for set in &self.sets {
            set.clear();
        }
        for &i in order.modified_order() {
            count += self.sets[i].save(Phase::Update, &plan).await?;
        }
        for &i in order.deleted_order() {
            count += self.sets[i].save(Phase::Delete, &plan).await?;
        }
        graph.finish();
        Ok(count)
    }
}
