use sql_orm::prelude::*;
#[path = "support/external_navigation_matrix.rs"]
mod matrix;

fn no_inverse(set: MappedDbSet<matrix::forward::DepartmentMap>) {
    use matrix::forward::*;
    set.query().include(Department::Employees);
}

fn no_direct(set: MappedDbSet<matrix::inverse::EmployeeMap>) {
    use matrix::inverse::*;
    set.query().include(Employee::Department);
}

fn missing_step(set: MappedDbSet<matrix::inverse::DepartmentMap>) {
    use matrix::inverse::*;
    set.query().include(Department::Employees.then(EmployeeMap::Department));
}

fn main() {}
