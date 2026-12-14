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

impl<E: Entity, T, B: Copy> NullableFieldExt for Field<E, Option<T>, B> {}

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

impl<E: Entity, B: Copy> TextFieldExt for Field<E, String, B> {}
impl<E: Entity, B: Copy> TextFieldExt for Field<E, Option<String>, B> {}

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
        impl<E: Entity, B: Copy> NumericFieldExt for Field<E, $ty, B> {}
        impl<E: Entity, B: Copy> NumericFieldExt for Field<E, Option<$ty>, B> {}
    )+};
}
numeric_fields!(i32, i64, f64, rust_decimal::Decimal);

/// Operand dispatch for a selector with a domain encoder.
#[doc(hidden)]
pub trait ConvertedOperand<D, S, Mode, const SHARED: bool> {
    fn bind(self, encode: fn(&D) -> SqlValue) -> SqlValue;
}

#[doc(hidden)]
pub struct DomainOperand;
#[doc(hidden)]
pub struct StorageOperand;

impl<D, S, const SHARED: bool> ConvertedOperand<D, S, DomainOperand, SHARED> for D {
    fn bind(self, encode: fn(&D) -> SqlValue) -> SqlValue {
        encode(&self)
    }
}

impl<D, S, V: FieldOperand<S>> ConvertedOperand<D, S, StorageOperand, false> for V {
    fn bind(self, _: fn(&D) -> SqlValue) -> SqlValue {
        self.into_field_value()
    }
}

#[doc(hidden)]
pub struct BorrowedDomainOperand;
impl<D, S, const SHARED: bool> ConvertedOperand<D, S, BorrowedDomainOperand, SHARED> for &D {
    fn bind(self, encode: fn(&D) -> SqlValue) -> SqlValue {
        encode(self)
    }
}

// When domain and storage coincide, route their shorthand operands through
// the domain encoder too. A nullable column still accepts an explicit NULL.
impl<S> ConvertedOperand<String, S, StorageOperand, true> for &str {
    fn bind(self, encode: fn(&String) -> SqlValue) -> SqlValue {
        encode(&self.to_owned())
    }
}
impl<S> ConvertedOperand<Option<String>, S, StorageOperand, true> for &str {
    fn bind(self, encode: fn(&Option<String>) -> SqlValue) -> SqlValue {
        encode(&Some(self.to_owned()))
    }
}
impl<D: SqlTypeMapping> ConvertedOperand<D, Option<D>, StorageOperand, true> for Option<D> {
    fn bind(self, encode: fn(&D) -> SqlValue) -> SqlValue {
        self.as_ref()
            .map(encode)
            .unwrap_or(SqlValue::TypedNull(D::SQL_SERVER_TYPE))
    }
}
impl<D> ConvertedOperand<Option<D>, Option<D>, StorageOperand, true> for D {
    fn bind(self, encode: fn(&Option<D>) -> SqlValue) -> SqlValue {
        encode(&Some(self))
    }
}

macro_rules! converted_comparisons {
    ($($name:ident),+) => {$(
        fn $name<M>(self, value: impl ConvertedOperand<D, S, M, SHARED>) -> Predicate {
            Predicate::$name(self.into(), Expr::value(value.bind(self.encoder())))
        }
    )+};
}

/// Comparisons and membership predicates using the conversion attached to a mapped column.
pub trait ConvertedFieldPredicateExt<D, S, const SHARED: bool>: Into<Expr> + Copy {
    #[doc(hidden)]
    fn encoder(self) -> fn(&D) -> SqlValue;

    converted_comparisons!(eq, ne, lt, lte, gt, gte);

    #[allow(clippy::wrong_self_convention)]
    fn is_in<M, V: ConvertedOperand<D, S, M, SHARED>>(
        self,
        values: impl IntoIterator<Item = V>,
    ) -> Predicate {
        Predicate::In(
            self.into(),
            values.into_iter().map(|v| v.bind(self.encoder())).collect(),
        )
    }
    fn not_in<M, V: ConvertedOperand<D, S, M, SHARED>>(
        self,
        values: impl IntoIterator<Item = V>,
    ) -> Predicate {
        Predicate::NotIn(
            self.into(),
            values.into_iter().map(|v| v.bind(self.encoder())).collect(),
        )
    }
}

impl<E: Entity, D, S, const SHARED: bool> ConvertedFieldPredicateExt<D, S, SHARED>
    for Field<E, S, sql_orm_core::conversion::QueryEncoder<D, SHARED>>
{
    fn encoder(self) -> fn(&D) -> SqlValue {
        self.binding().0
    }
}
