use directory_domain::{Department, Employee};
use sql_orm::prelude::*;

pub struct DepartmentMap;
pub struct EmployeeMap;

fn restore_department(id: i64) -> Result<Department, OrmError> {
    Department::restore(id).map_err(OrmError::mapping)
}

#[entity_mapping(Department, writable, factory = restore_department)]
impl EntityConfiguration<Department> for DepartmentMap {
    fn configure(b: &mut EntityBuilder<Department>) {
        b.to_table("departments");
        b.has_key::<i64>(Department::id)
            .getter(Department::id)
            .is_identity();
    }
}

#[entity_mapping(Employee, writable)]
impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(b: &mut EntityBuilder<Employee>) {
        b.to_table("employees");
        b.has_key::<i64>(Employee::id).is_identity();
        b.property::<Option<i64>>(Employee::department_id);
        b.property::<String>(Employee::name).has_max_length(100);
        b.belongs_to::<DepartmentMap>()
            .foreign_key(Employee::department_id)
            .inverse_many(Department::Employees);
    }
}

#[derive(Clone, Entity)]
#[orm(table = "offices")]
pub struct Office {
    #[orm(primary_key)]
    pub id: i64,
}

#[derive(DbContext)]
pub struct Directory {
    pub departments: MappedDbSet<DepartmentMap>,
    pub employees: MappedDbSet<EmployeeMap>,
    pub offices: DbSet<Office>,
}
