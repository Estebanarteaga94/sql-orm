use directory_domain::{Department, Employee};
use directory_storage::*;
use sql_orm::prelude::*;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = Directory::connect(&std::env::var("DATABASE_URL")?).await?;
    let department = db.departments.add_tracked(Department::new(vec![Employee {
        id: 0,
        department_id: None,
        name: "Ana".into(),
    }]));
    db.save_changes().await?;
    let id = department.id();
    let employee_id = department.employees[0].id;
    assert!(id > 0 && employee_id > 0);
    assert_eq!(department.employees[0].department_id, Some(id));

    drop(department);

    let mut loaded = db
        .departments
        .query()
        .filter(<Department as DepartmentFields>::id.eq(id))
        .include(Department::Employees)
        .first_tracked()
        .await?
        .ok_or("department missing")?;
    assert_eq!(loaded.employees.len(), 1);
    loaded.employees[0].name = "Ana María".into();
    db.save_changes().await?;

    let employee = db
        .employees
        .query()
        .filter(Employee::id.eq(employee_id))
        .first()
        .await?
        .ok_or("employee missing")?;
    assert_eq!(employee.name, "Ana María");
    println!("Department {id}, employee {employee_id}: {}", employee.name);
    Ok(())
}
