use sql_orm::prelude::*;
use sql_orm_test_domain::EmployeeProfile as Employee;

#[derive(TenantContext)]
struct Tenant {
    tenant_id: i64,
}

struct EmployeeMap;

#[entity_mapping(Employee)]
impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(b: &mut EntityBuilder<Employee>) {
        b.has_tenant::<Tenant>();
        b.has_key::<i64>(Employee::id).column_name("TENANT_ID");
        b.property::<Option<String>>(Employee::name);
        b.property::<bool>(Employee::active);
    }
}

fn main() {}
