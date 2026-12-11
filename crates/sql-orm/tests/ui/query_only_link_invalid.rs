use sql_orm::prelude::*;
use sql_orm_test_domain::scalar::{Department, Employee};

#[derive(Clone, Entity)]
struct Parent {
    id: i64,
    #[orm(has_many(foreign_key = parent_id))]
    children: Vec<Child>,
}

#[derive(Clone, Entity)]
struct Child {
    id: i64,
    #[orm(foreign_key(entity = Parent, column = id))]
    parent_id: i64,
}

struct DepartmentMap;
#[entity_mapping(Department)]
impl EntityConfiguration<Department> for DepartmentMap {
    fn configure(b: &mut EntityBuilder<Department>) {
        b.has_key::<i64>(Department::id);
    }
}

struct EmployeeMap;
#[entity_mapping(Employee)]
impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(b: &mut EntityBuilder<Employee>) {
        b.has_key::<i64>(Employee::id);
        b.property::<i64>(Employee::department_id);
        b.belongs_to::<DepartmentMap>().foreign_key(Employee::department_id);
    }
}

fn derived(db: DbSet<Child>) {
    db.query().include(Child::Parent);
    Parent::Children.then(Child::Parent);
}

fn mapped(db: MappedDbSet<EmployeeMap>) {
    db.query().include(EmployeeMap::Department);
}

fn mapped_next<R: Entity, P: IncludePath<R, Target = sql_orm::core::MappingSource<EmployeeMap>>>(previous: P) {
    previous.then(EmployeeMap::Department);
}

fn main() {}
