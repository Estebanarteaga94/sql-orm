use crate::expr::{ColumnRef, Expr, TableRef};
use sql_orm_core::{Entity, EntityColumn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirection {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrderBy {
    pub table: TableRef,
    pub column_name: &'static str,
    pub direction: SortDirection,
}

impl OrderBy {
    pub const fn new(table: TableRef, column_name: &'static str, direction: SortDirection) -> Self {
        Self {
            table,
            column_name,
            direction,
        }
    }

    pub fn asc<E: Entity>(column: EntityColumn<E>) -> Self {
        let column_ref = ColumnRef::for_entity_column(column);
        Self::new(column_ref.table, column_ref.column_name, SortDirection::Asc)
    }

    pub fn desc<E: Entity>(column: EntityColumn<E>) -> Self {
        let column_ref = ColumnRef::for_entity_column(column);
        Self::new(
            column_ref.table,
            column_ref.column_name,
            SortDirection::Desc,
        )
    }
}

/// Scalar expression and direction of one SELECT ordering criterion.
#[derive(Debug, Clone, PartialEq)]
pub struct SortExpr {
    pub expr: Expr,
    pub direction: SortDirection,
}

impl From<OrderBy> for SortExpr {
    fn from(order: OrderBy) -> Self {
        Self {
            expr: Expr::Column(ColumnRef::new(
                order.table,
                order.column_name,
                order.column_name,
            )),
            direction: order.direction,
        }
    }
}

impl PartialEq<OrderBy> for SortExpr {
    fn eq(&self, other: &OrderBy) -> bool {
        self == &Self::from(*other)
    }
}

impl PartialEq<SortExpr> for OrderBy {
    fn eq(&self, other: &SortExpr) -> bool {
        other == self
    }
}

impl Expr {
    pub fn asc(self) -> SortExpr {
        SortExpr {
            expr: self,
            direction: SortDirection::Asc,
        }
    }
    pub fn desc(self) -> SortExpr {
        SortExpr {
            expr: self,
            direction: SortDirection::Desc,
        }
    }
}
