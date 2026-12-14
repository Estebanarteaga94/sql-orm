use std::fmt;
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Email(String);

#[derive(Debug)]
pub struct InvalidEmail;

impl fmt::Display for InvalidEmail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("expected a local part and a domain separated by @")
    }
}

impl std::error::Error for InvalidEmail {}

impl Email {
    pub fn new(value: String) -> Result<Self, InvalidEmail> {
        let (local, domain) = value.split_once('@').ok_or(InvalidEmail)?;
        if local.is_empty()
            || domain.is_empty()
            || domain.contains('@')
            || value.contains(char::is_whitespace)
        {
            return Err(InvalidEmail);
        }
        Ok(Self(value))
    }

    pub fn value(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Customer {
    pub id: Uuid,
    pub name: String,
    pub email: Email,
    pub phone: Option<String>,
    pub is_active: bool,
}

impl Customer {
    pub fn new(id: Uuid, name: String, email: Email, phone: Option<String>) -> Self {
        Self {
            id,
            name,
            email,
            phone,
            is_active: true,
        }
    }
}
