//! Explicit collection loading for an existing derived entity.
use crate::core::{Entity, FromRow, OrmError};
use crate::{
    DbSet, EntityPrimaryKey, IncludeCollection, Relation, SoftDeleteEntity, TenantScopedEntity,
    ToMany, Tracked,
};

/// An entity and the context set used for its explicit loads.
pub struct EntityEntry<'a, E: Entity> {
    entity: &'a mut E,
    set: &'a DbSet<E>,
}

impl<E: EntityPrimaryKey> EntityEntry<'_, E> {
    /// Loads a declared collection. Loading preserves the tracking state of the root.
    pub async fn load<J>(&mut self, relation: Relation<E, J, ToMany>) -> Result<(), OrmError>
    where
        E: IncludeCollection<J>,
        J: Clone + EntityPrimaryKey + FromRow + SoftDeleteEntity + TenantScopedEntity,
    {
        self.set.load_collection(self.entity, relation).await
    }
}

#[doc(hidden)]
pub trait EntrySource {
    type Model: Entity;
    fn bind_entry<'a>(&'a mut self, set: &'a DbSet<Self::Model>) -> EntityEntry<'a, Self::Model>;
}

impl<E: Entity> EntrySource for E {
    type Model = E;
    fn bind_entry<'a>(&'a mut self, set: &'a DbSet<E>) -> EntityEntry<'a, E> {
        EntityEntry { entity: self, set }
    }
}

impl<E: Entity> EntrySource for Tracked<E> {
    type Model = E;
    fn bind_entry<'a>(&'a mut self, set: &'a DbSet<E>) -> EntityEntry<'a, E> {
        EntityEntry {
            entity: self.current_mut_without_state_change(),
            set,
        }
    }
}
