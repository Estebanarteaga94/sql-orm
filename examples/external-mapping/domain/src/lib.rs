#[derive(Clone)]
pub struct Department {
    id: i64,
    pub employees: Vec<Employee>,
}

impl Department {
    pub fn new(employees: Vec<Employee>) -> Self {
        Self { id: 0, employees }
    }

    pub fn id(&self) -> i64 {
        self.id
    }

    pub fn restore(id: i64) -> Result<Self, &'static str> {
        if id <= 0 {
            return Err("a stored department must have a positive id");
        }
        Ok(Self {
            id,
            employees: Vec::new(),
        })
    }
}

#[derive(Clone)]
pub struct Employee {
    pub id: i64,
    pub department_id: Option<i64>,
    pub name: String,
}
