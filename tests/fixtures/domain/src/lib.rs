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

#[derive(Clone, Debug, PartialEq)]
pub struct EmployeeBadge {
    id: i64,
    pub label: String,
    pub version: Vec<u8>,
}

impl EmployeeBadge {
    pub fn draft(label: String) -> Self {
        Self {
            id: 0,
            label,
            version: Vec::new(),
        }
    }

    pub fn restore(id: i64, label: String, version: Vec<u8>) -> Result<Self, &'static str> {
        if label.is_empty() {
            return Err("empty badge label");
        }
        Ok(Self { id, label, version })
    }

    pub fn id(&self) -> i64 {
        self.id
    }
}
