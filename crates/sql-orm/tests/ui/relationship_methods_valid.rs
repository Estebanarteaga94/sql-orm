use sql_orm::prelude::*;

#[derive(Clone, Entity)]
struct Department {
    id: i64,
    active: bool,
    #[orm(has_many(foreign_key = department_id))]
    employees: Vec<Employee>,
}

#[derive(Clone, Entity)]
struct Employee {
    id: i64,
    #[orm(foreign_key(entity = Department, column = id))]
    department_id: Option<i64>,
}

#[derive(DbContext)]
struct Directory {
    employees: DbSet<Employee>,
    departments: DbSet<Department>,
}

#[derive(FromRow)]
struct EmployeeSummary {
    id: i64,
    department: Option<i64>,
}

async fn report(db: &Directory) -> Result<Vec<EmployeeSummary>, OrmError> {
    db.employees
        .query()
        .where_has(Employee::Department, Department::active.eq(true))?
        .left_join_relation(Employee::Department.aliased("d"))?
        .select_as::<EmployeeSummary>((Employee::id, Department::id.aliased("d").as_("department")))
        .all()
        .await
}

async fn composed_report(db: &Directory) -> Result<Vec<EmployeeSummary>, OrmError> {
    db.employees.query().composed()
        .left_join_relation(Employee::Department.aliased("dept"))
        .select_as::<EmployeeSummary>((Employee::id, Department::id.aliased("dept").as_("department")))
        .all().await
}

async fn load(
    db: &Directory,
    plain: &mut Department,
    tracked: &mut Tracked<Department>,
) -> Result<(), OrmError> {
    db.entry(plain).load(Department::Employees).await?;
    db.entry(tracked).load(Department::Employees).await
}

fn main() {}
