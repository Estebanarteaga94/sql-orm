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

// Four independent domain shapes mapped to the same two test tables.
macro_rules! directory {
    ($module:ident, { $($forward:tt)* }, { $($inverse:tt)* }) => {
        pub mod $module {
            #[derive(Clone)]
            pub struct Employee {
                pub id: i64,
                pub department_id: i64,
                $($forward)*
            }
            #[derive(Clone, Default)]
            pub struct Department {
                pub id: i64,
                $($inverse)*
            }
        }
    };
}
directory!(scalar, {}, {});
directory!(forward, {pub department: Option<Department>}, {});
directory!(inverse, {}, {pub employees: Vec<Employee>});
directory!(bidirectional, {pub department: Option<Department>}, {pub employees: Vec<Employee>});

pub struct CustomerRecord<Key> {
    pub id: Key,
    pub name: String,
    pub active: bool,
    pub phone: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Email(String);

#[derive(Debug)]
pub struct InvalidEmail;

impl std::fmt::Display for InvalidEmail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("email requires @")
    }
}
impl std::error::Error for InvalidEmail {}

impl Email {
    pub fn new(value: String) -> Result<Self, InvalidEmail> {
        if value.contains('@') {
            Ok(Self(value))
        } else {
            Err(InvalidEmail)
        }
    }

    pub fn value(&self) -> String {
        self.0.clone()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Customer {
    pub id: i64,
    pub email: Email,
    pub active: bool,
}

pub struct Contact {
    pub id: i64,
    email: Option<Email>,
}

impl Contact {
    pub fn email(&self) -> Option<Email> {
        self.email.clone()
    }
    pub fn restore(id: i64, email: Option<Email>) -> Self {
        Self { id, email }
    }
}
