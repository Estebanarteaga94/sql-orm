//! Transient registrations for native collections reachable from an Added root.
use std::any::{Any, TypeId};
use std::collections::{HashMap, HashSet};

use crate::core::{ColumnValue, Entity, EntityMetadata, OrmError};
use crate::tracking::{RegisteredTracked, principal_relationship_values};
use crate::{
    DbSet, EntityPersist, EntityPersistMode, EntityPrimaryKey, EntityState, RelationshipCommand,
    RelationshipMutationSource, Tracked, TrackingRegistryHandle,
};

#[doc(hidden)]
pub type RestoreCollection<E> = Box<dyn FnOnce(&mut E) + Send>;
type StageChildren = fn(
    &mut AddedGraph<'_>,
    usize,
    &[ColumnValue],
    &mut dyn Any,
) -> Result<RestoreCollection<dyn Any>, OrmError>;

#[doc(hidden)]
pub struct AddedGraph<'a> {
    registry: TrackingRegistryHandle,
    entities: &'a [&'static EntityMetadata],
    handlers: HashMap<TypeId, StageChildren>,
    temporary: HashSet<usize>,
    commands: Vec<RelationshipCommand>,
    roots: Vec<Box<dyn FnOnce() + Send>>,
}

impl<'a> AddedGraph<'a> {
    pub fn new(registry: TrackingRegistryHandle, entities: &'a [&'static EntityMetadata]) -> Self {
        Self {
            registry,
            entities,
            handlers: HashMap::new(),
            temporary: HashSet::new(),
            commands: Vec::new(),
            roots: Vec::new(),
        }
    }

    pub fn register<E: Clone + RelationshipMutationSource + EntityPersist>(
        &mut self,
        _: &DbSet<E>,
    ) {
        self.handlers.insert(TypeId::of::<E>(), stage_children::<E>);
    }

    pub fn collect_roots<E: Clone + RelationshipMutationSource>(
        &mut self,
        _: &DbSet<E>,
    ) -> Result<(), OrmError> {
        if !E::HAS_ADDED_COLLECTIONS {
            return Ok(());
        }
        for entry in self.registry.tracked_for::<E>() {
            if entry.state() == EntityState::Added
                && !self.temporary.contains(&entry.registration_id())
            {
                self.collect_root(entry)?;
            }
        }
        Ok(())
    }

    fn collect_root<E: Clone + RelationshipMutationSource>(
        &mut self,
        entry: RegisteredTracked<E>,
    ) -> Result<(), OrmError> {
        let changes = entry
            .current_clone()
            .stage_added_collections(self, entry.registration_id())?;
        if !changes.is_empty() {
            let registry = self.registry.clone();
            self.roots.push(Box::new(move || {
                let Some(mut persisted) =
                    registry.current_snapshot_of::<E>(entry.registration_id())
                else {
                    return;
                };
                for restore in changes {
                    restore(&mut persisted);
                }
                entry.sync_persisted(persisted);
            }));
        }
        Ok(())
    }

    pub fn collection<P: EntityPrimaryKey, C: Entity>(
        &mut self,
        parent: &mut P,
        id: usize,
        field: &'static str,
        access: fn(&mut P) -> &mut Vec<C>,
        writes: &mut Vec<RestoreCollection<P>>,
    ) -> Result<(), OrmError> {
        if access(parent).is_empty() {
            return Ok(());
        }
        let nav = P::metadata()
            .navigation(field)
            .expect("generated collection metadata");
        let context =
            crate::context::has_many_relationship_command_context(id, parent, nav, self.entities)?;
        let (_, assignments) = principal_relationship_values(&context)?;
        let stage = self
            .handlers
            .get(&TypeId::of::<C>())
            .ok_or_else(|| OrmError::compile(format!("missing DbSet for collection {field}")))?;
        let restore = stage(self, id, &assignments, access(parent))?;
        writes.push(Box::new(move |persisted| restore(access(persisted))));
        Ok(())
    }

    pub fn take_commands(&mut self) -> Vec<RelationshipCommand> {
        std::mem::take(&mut self.commands)
    }

    pub fn finish(mut self) {
        for restore in self.roots.drain(..) {
            restore();
        }
    }
}

fn stage_children<C: Clone + EntityPersist + RelationshipMutationSource>(
    graph: &mut AddedGraph<'_>,
    parent: usize,
    assignments: &[ColumnValue],
    values: &mut dyn Any,
) -> Result<RestoreCollection<dyn Any>, OrmError> {
    let values = values
        .downcast_mut::<Vec<C>>()
        .expect("registered collection type");
    let mut children = Vec::with_capacity(values.len());
    for child in values.drain(..) {
        if matches!(child.persist_mode()?, EntityPersistMode::Update(_)) {
            return Err(OrmError::compile(format!(
                "new collection dependent {} already has a generated key",
                C::metadata().rust_name
            )));
        }
        let mut tracked = Tracked::from_added(child);
        tracked.attach_registry_added(graph.registry.clone());
        let id = tracked
            .relationship_registration_id()
            .expect("registered dependent");
        graph.temporary.insert(id);
        graph
            .commands
            .push(RelationshipCommand::attach_new_dependent(
                parent,
                id,
                assignments.to_vec(),
            ));
        let nested = if C::HAS_ADDED_COLLECTIONS {
            tracked
                .current()
                .clone()
                .stage_added_collections(graph, id)?
        } else {
            Vec::new()
        };
        children.push((tracked, nested));
    }
    Ok(Box::new(move |target| {
        let values = target
            .downcast_mut::<Vec<C>>()
            .expect("registered collection type");
        *values = children
            .into_iter()
            .map(|(tracked, nested)| {
                let mut child = tracked.into_current();
                for restore in nested {
                    restore(&mut child);
                }
                child
            })
            .collect();
    }))
}

impl Drop for AddedGraph<'_> {
    fn drop(&mut self) {
        // On failure the root still owns its pending graph (or receives it on rollback).
        // A retry must discover those children again from that root exactly once.
        for id in &self.temporary {
            self.registry.unregister(*id);
        }
    }
}
