use sql_orm::prelude::*;
#[path = "support/external_navigation_matrix.rs"]
mod matrix;

async fn scalar_only(set: MappedDbSet<matrix::scalar::EmployeeMap>) -> Result<(), OrmError> {
    use matrix::scalar::*;
    let _: Vec<Employee> = set.query().where_has(EmployeeMap::Department, Department::id.eq(1_i64))?.all().await?;
    Ok(())
}

async fn direct(set: MappedDbSet<matrix::forward::EmployeeMap>) -> Result<(), OrmError> {
    use matrix::forward::*;
    let _: Option<Employee> = set.query().include(Employee::Department).first().await?;
    Ok(())
}

async fn inverse(set: MappedDbSet<matrix::inverse::DepartmentMap>) -> Result<(), OrmError> {
    use matrix::inverse::*;
    let _: Vec<Department> = set.query().include(Department::Employees.joined().max_joined_rows(100)).all().await?;
    Ok(())
}

async fn both(set: MappedDbSet<matrix::bidirectional::DepartmentMap>) -> Result<(), OrmError> {
    use matrix::bidirectional::*;
    let _: Vec<Department> = set.query()
        .where_missing(Department::Employees.then(Employee::Department), Department::id.eq(2_i64))?
        .include(Department::Employees.then(Employee::Department).then(Department::Employees))
        .all().await?;
    Ok(())
}

fn main() {}
