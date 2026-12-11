//! Dispatch the single include entry point by the requested execution strategy.
use super::*;
use crate::Relation;

/// An explicitly joined direct relationship, optionally bounded for a collection.
pub struct JoinedRelation<E: Entity, J: Entity, C> {
    relation: Relation<E, J, C>,
    limit: Option<usize>,
}

/// Selects joined loading for a direct relationship. Available from the prelude.
pub trait RelationLoadExt<E: Entity, J: Entity, C> {
    /// Requests a left join. Windowed collection reads select roots before loading children.
    fn joined(self) -> JoinedRelation<E, J, C>;
}

impl<E: Entity, J: Entity, C> RelationLoadExt<E, J, C> for Relation<E, J, C> {
    fn joined(self) -> JoinedRelation<E, J, C> {
        JoinedRelation {
            relation: self,
            limit: Some(crate::dbset_query::DEFAULT_INCLUDE_MANY_JOIN_ROW_LIMIT),
        }
    }
}

impl<E: Entity, J: Entity, C: sql_orm_core::CollectionCardinality> JoinedRelation<E, J, C> {
    /// Sets this collection’s joined-row limit (default 10,000).
    pub fn max_joined_rows(mut self, limit: usize) -> Self {
        self.limit = Some(limit);
        self
    }

    /// Removes the joined-row limit for this collection.
    pub fn unbounded_join(mut self) -> Self {
        self.limit = None;
        self
    }
}

/// Records a path on a composed entity graph.
pub trait IncludeRequest<E: Entity, Mode> {
    #[doc(hidden)]
    fn add(self, graph: &mut DbSetQueryIncludes<E>) -> Result<(), OrmError>;
}

impl<E: Entity, P: IncludePath<E>> IncludeRequest<E, ()> for P {
    fn add(self, graph: &mut DbSetQueryIncludes<E>) -> Result<(), OrmError> {
        self.register(graph, None)
    }
}

impl<E, J, C> IncludeRequest<E, (C,)> for JoinedRelation<E, J, C>
where
    E: Entity + SoftDeleteEntity + TenantScopedEntity,
    J: GraphEntity + Clone + SoftDeleteEntity + TenantScopedEntity,
    C: IncludeCardinality<E, J>,
{
    fn add(self, graph: &mut DbSetQueryIncludes<E>) -> Result<(), OrmError> {
        self.relation.register(graph, None)?;
        let path = &mut graph.paths[graph.active_path];
        let load = EdgeLoad::Join {
            limit: self.limit.filter(|_| path.many),
        };
        if path.load.joined() && path.load != load {
            return Err(OrmError::compile(format!(
                "conflicting joined-row limits for `{}`",
                path.endpoint.rust_field
            )));
        }
        path.load = load;
        Ok(())
    }
}
