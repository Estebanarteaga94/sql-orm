use sql_orm::prelude::*;
use sql_orm_test_domain::EmployeeProfile as Employee;

struct UnknownMap;
#[entity_mapping(Employee)]
impl EntityConfiguration<Employee> for UnknownMap {
    fn configure(b: &mut EntityBuilder<Employee>) {
        b.property(Employee::missing);
    }
}

struct WrongModelMap;
#[entity_mapping(Employee)]
impl EntityConfiguration<Employee> for WrongModelMap {
    fn configure(b: &mut EntityBuilder<Employee>) {
        b.property(Customer::id);
    }
}

struct InvalidOptionMap;
#[entity_mapping(Employee)]
impl EntityConfiguration<Employee> for InvalidOptionMap {
    fn configure(b: &mut EntityBuilder<Employee>) {
        b.has_key(Employee::id).has_max_length(80);
        b.property(Employee::name);
        b.property(Employee::active);
    }
}

fn main() {}
