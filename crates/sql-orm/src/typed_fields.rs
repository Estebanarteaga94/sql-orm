use crate::query_predicates::like_literal;
use sql_orm_core::{Entity, Field, SqlTypeMapping, SqlValue};
use sql_orm_query::{Expr, Predicate};

/// A literal compatible with a field's declared Rust type.
pub trait FieldOperand<T> {
    fn into_field_value(self) -> SqlValue;
}

impl<T: SqlTypeMapping> FieldOperand<T> for T {
    fn into_field_value(self) -> SqlValue {
        self.to_sql_value()
    }
}

impl<T: SqlTypeMapping> FieldOperand<Option<T>> for T {
    fn into_field_value(self) -> SqlValue {
        self.to_sql_value()
    }
}

impl FieldOperand<String> for &str {
    fn into_field_value(self) -> SqlValue {
        SqlValue::String(self.into())
    }
}

impl FieldOperand<Option<String>> for &str {
    fn into_field_value(self) -> SqlValue {
        SqlValue::String(self.into())
    }
}

/// Builds parameterized comparisons with the same AST as legacy columns.
pub trait FieldPredicateExt<T>: Into<Expr> + Sized {
    fn eq(self, value: impl FieldOperand<T>) -> Predicate {
        Predicate::eq(self.into(), Expr::value(value.into_field_value()))
    }

    fn ne(self, value: impl FieldOperand<T>) -> Predicate {
        Predicate::ne(self.into(), Expr::value(value.into_field_value()))
    }

    fn lt(self, value: impl FieldOperand<T>) -> Predicate {
        Predicate::lt(self.into(), Expr::value(value.into_field_value()))
    }

    fn lte(self, value: impl FieldOperand<T>) -> Predicate {
        Predicate::lte(self.into(), Expr::value(value.into_field_value()))
    }

    fn gt(self, value: impl FieldOperand<T>) -> Predicate {
        Predicate::gt(self.into(), Expr::value(value.into_field_value()))
    }

    fn gte(self, value: impl FieldOperand<T>) -> Predicate {
        Predicate::gte(self.into(), Expr::value(value.into_field_value()))
    }

    #[allow(clippy::wrong_self_convention)]
    fn is_in<V: FieldOperand<T>>(self, values: impl IntoIterator<Item = V>) -> Predicate {
        Predicate::In(
            self.into(),
            values.into_iter().map(V::into_field_value).collect(),
        )
    }

    fn not_in<V: FieldOperand<T>>(self, values: impl IntoIterator<Item = V>) -> Predicate {
        Predicate::NotIn(
            self.into(),
            values.into_iter().map(V::into_field_value).collect(),
        )
    }
}

impl<E: Entity, T> FieldPredicateExt<T> for Field<E, T> {}

#[allow(clippy::wrong_self_convention)]
pub trait NullableFieldExt: Into<Expr> + Sized {
    fn is_null(self) -> Predicate {
        Predicate::is_null(self.into())
    }
    fn is_not_null(self) -> Predicate {
        Predicate::is_not_null(self.into())
    }
}

impl<E: Entity, T> NullableFieldExt for Field<E, Option<T>> {}

pub trait TextFieldExt: Into<Expr> + Sized {
    fn upper(self) -> Expr {
        Expr::function(sql_orm_query::SqlFunction::Upper, vec![self.into()])
    }

    fn contains(self, value: impl Into<String>) -> Predicate {
        like_literal(self.into(), value.into(), "%", "%")
    }

    fn starts_with(self, value: impl Into<String>) -> Predicate {
        like_literal(self.into(), value.into(), "", "%")
    }

    fn ends_with(self, value: impl Into<String>) -> Predicate {
        like_literal(self.into(), value.into(), "%", "")
    }
}

impl<E: Entity> TextFieldExt for Field<E, String> {}
impl<E: Entity> TextFieldExt for Field<E, Option<String>> {}

/// Aggregations over a numeric field, including its nullable form.
pub trait NumericFieldExt: Into<Expr> + Sized {
    fn sum_expr(self) -> sql_orm_query::AggregateExpr {
        sql_orm_query::AggregateExpr::sum(self)
    }
    fn avg_expr(self) -> sql_orm_query::AggregateExpr {
        sql_orm_query::AggregateExpr::avg(self)
    }
}
macro_rules! numeric_fields {
    ($($ty:ty),+) => {$(
        impl<E: Entity> NumericFieldExt for Field<E, $ty> {}
        impl<E: Entity> NumericFieldExt for Field<E, Option<$ty>> {}
    )+};
}
numeric_fields!(i32, i64, f64, rust_decimal::Decimal);
