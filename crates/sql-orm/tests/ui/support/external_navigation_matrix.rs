use sql_orm::migrate::ModelSnapshot;
use sql_orm::prelude::*;

#[derive(SoftDeleteFields)]
pub struct HiddenDepartment {
    #[orm(deleted_by)]
    pub deleted_by: Option<String>,
}

macro_rules! directory {
    ($module:ident, [$($collection:ident)?], $($endpoints:tt)*) => {
        pub mod $module {
            use super::*;
            pub use sql_orm_test_domain::$module::{Department, Employee};
            pub struct EmployeeMap;
            pub struct DepartmentMap;
            #[entity_mapping(Employee)]
            impl EntityConfiguration<Employee> for EmployeeMap {
                fn configure(b: &mut EntityBuilder<Employee>) {
                    b.to_table("staff");
                    b.has_key::<i64>(Employee::id);
                    b.property::<i64>(Employee::department_id).column_name("dept_fk");
                    b.belongs_to::<DepartmentMap>().foreign_key(Employee::department_id) $($endpoints)*;
                }
            }
            fn department(id: i64) -> Result<Department, OrmError> {
                Ok(Department { id, $($collection: Vec::new(),)? })
            }
            #[entity_mapping(Department, factory = department)]
            impl EntityConfiguration<Department> for DepartmentMap {
                fn configure(b: &mut EntityBuilder<Department>) {
                    b.to_table("departments").has_schema("org");
                    b.has_soft_delete::<HiddenDepartment>();
                    b.has_key::<i64>(Department::id).column_name("dept_key");
                }
            }
            pub fn snapshot() -> ModelSnapshot {
                ModelSnapshot::from_entities(&[EmployeeMap::metadata(), DepartmentMap::metadata()])
            }
        }
    }
}

directory!(scalar, [],);
directory!(forward, [], .navigation(Employee::Department));
directory!(inverse, [employees], .inverse_many(Department::Employees));
directory!(bidirectional, [employees], .navigation(Employee::Department).inverse_many(Department::Employees));
