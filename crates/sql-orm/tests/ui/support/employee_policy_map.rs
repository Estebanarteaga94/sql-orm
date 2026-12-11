use sql_orm::prelude::*;
pub use sql_orm_test_domain::EmployeeProfile as Employee;

#[derive(TenantContext)]
pub struct Tenant {
    pub tenant_id: i64,
}

#[derive(AuditFields)]
pub struct Audit {
    #[orm(created_by, updatable = false)]
    pub created_by: String,
    #[orm(updated_by, insertable = false)]
    pub updated_by: Option<String>,
}

#[derive(SoftDeleteFields)]
pub struct SoftDelete {
    #[orm(deleted_by)]
    pub deleted_by: Option<String>,
}

pub struct EmployeeMap;

#[entity_mapping(Employee, writable)]
impl EntityConfiguration<Employee> for EmployeeMap {
    fn configure(b: &mut EntityBuilder<Employee>) {
        b.to_table("sql_orm_map006_employees");
        b.has_tenant::<Tenant>()
            .has_soft_delete::<SoftDelete>()
            .has_audit::<Audit>();
        b.has_key::<i64>(Employee::id).is_identity();
        b.property::<Option<String>>(Employee::name)
            .column_name("display_name");
        b.property::<bool>(Employee::active);
    }
}
