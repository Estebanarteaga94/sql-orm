use crate::AliasedEntityColumn;
use sql_orm_core::{Entity, EntityColumn, OrmError};
use sql_orm_query::{Expr, SelectProjection, SelectQuery};

/// Checks the result column names and their sources before mapping a full entity.
pub(crate) fn validate_entity_projection<E: Entity>(query: &SelectQuery) -> Result<(), OrmError> {
    if query.projection.is_empty() {
        return Ok(());
    }

    let metadata = E::metadata();
    for field in metadata.columns {
        let present = query.projection.iter().any(|item| {
            item.alias.as_deref() == Some(field.column_name)
                && matches!(&item.expr, Expr::Column(column)
                    if column.table == query.from && column.column_name == field.column_name)
        });
        if !present {
            return Err(OrmError::compile(format!(
                "loading `{}` requires root column `{}` under its mapped name; use all_as or first_as for a DTO projection",
                metadata.rust_name, field.column_name
            )));
        }
    }
    Ok(())
}

/// Includes rebuild the SELECT list with the root and prefixed related columns.
pub(crate) fn validate_include_projection<E: Entity>(query: &SelectQuery) -> Result<(), OrmError> {
    validate_entity_projection::<E>(query)?;
    if query.projection.len() > E::metadata().columns.len() {
        return Err(OrmError::compile(
            "an include would discard extra projected columns; use all_as or first_as for a DTO projection",
        ));
    }
    Ok(())
}

pub trait SelectProjections {
    fn into_select_projections(self) -> Vec<SelectProjection>;
}

impl<P> SelectProjections for Vec<P>
where
    P: Into<SelectProjection>,
{
    fn into_select_projections(self) -> Vec<SelectProjection> {
        self.into_iter().map(Into::into).collect()
    }
}

impl<P, const N: usize> SelectProjections for [P; N]
where
    P: Into<SelectProjection>,
{
    fn into_select_projections(self) -> Vec<SelectProjection> {
        self.into_iter().map(Into::into).collect()
    }
}

impl SelectProjections for SelectProjection {
    fn into_select_projections(self) -> Vec<SelectProjection> {
        vec![self]
    }
}

impl SelectProjections for Expr {
    fn into_select_projections(self) -> Vec<SelectProjection> {
        vec![SelectProjection::from(self)]
    }
}

impl<E: Entity, T, B: Copy> SelectProjections for crate::Field<E, T, B> {
    fn into_select_projections(self) -> Vec<SelectProjection> {
        vec![self.into()]
    }
}

impl<E> SelectProjections for EntityColumn<E>
where
    E: Entity,
{
    fn into_select_projections(self) -> Vec<SelectProjection> {
        vec![SelectProjection::from(self)]
    }
}

impl<E> SelectProjections for AliasedEntityColumn<E>
where
    E: Entity,
{
    fn into_select_projections(self) -> Vec<SelectProjection> {
        vec![SelectProjection::from(self)]
    }
}

macro_rules! impl_select_projections_tuple {
    ($($name:ident),+ $(,)?) => {
        impl<$($name),+> SelectProjections for ($($name,)+)
        where
            $($name: Into<SelectProjection>),+
        {
            #[allow(non_snake_case)]
            fn into_select_projections(self) -> Vec<SelectProjection> {
                let ($($name,)+) = self;
                vec![$($name.into()),+]
            }
        }
    };
}

impl_select_projections_tuple!(A);
impl_select_projections_tuple!(A, B);
impl_select_projections_tuple!(A, B, C);
impl_select_projections_tuple!(A, B, C, D);
impl_select_projections_tuple!(A, B, C, D, E);
impl_select_projections_tuple!(A, B, C, D, E, F);
impl_select_projections_tuple!(A, B, C, D, E, F, G);
impl_select_projections_tuple!(A, B, C, D, E, F, G, H);
impl_select_projections_tuple!(A, B, C, D, E, F, G, H, I);
impl_select_projections_tuple!(A, B, C, D, E, F, G, H, I, J);
impl_select_projections_tuple!(A, B, C, D, E, F, G, H, I, J, K);
impl_select_projections_tuple!(A, B, C, D, E, F, G, H, I, J, K, L);
