use sql_orm::prelude::*;
use sql_orm_test_domain::Employee;

fn private_id<M: EntityMapping<Model = Employee>>() -> MappedField<M, i64> {
    MappedField::mapped(&EntityColumn::new("id", "id"), |employee| &employee.id)
}

fn main() {}
