#[derive(Debug, PartialEq)]
pub struct Employee {
    id: i64,
}

impl Employee {
    pub fn new(id: i64) -> Option<Self> {
        (id > 0).then_some(Self { id })
    }

    pub fn id(&self) -> i64 {
        self.id
    }
}

pub type EmployeeId = i64;

pub struct EmployeeProfile {
    pub id: EmployeeId,
    pub name: Option<String>,
    pub active: bool,
}
