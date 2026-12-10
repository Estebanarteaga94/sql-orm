use sql_orm_core::OrmError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pagination {
    pub offset: u64,
    pub limit: u64,
}

impl Pagination {
    pub const fn new(offset: u64, limit: u64) -> Self {
        Self { offset, limit }
    }

    /// Preserves the infallible constructor. An overflowing offset saturates to
    /// `u64::MAX`, which is rejected when compiling SQL Server pagination.
    pub const fn page(page: u64, page_size: u64) -> Self {
        let offset = page.saturating_sub(1).saturating_mul(page_size);
        Self::new(offset, page_size)
    }

    /// Validates a page request before building the rest of the query.
    pub fn try_page(page: u64, page_size: u64) -> Result<Self, OrmError> {
        let pagination = Self::page(page, page_size);
        pagination.checked_bounds()?;
        Ok(pagination)
    }

    /// Returns bounds suitable for signed SQL Server OFFSET/FETCH parameters.
    pub fn checked_bounds(self) -> Result<(i64, i64), OrmError> {
        if self.limit == 0 {
            return Err(OrmError::compile("pagination limit must be positive"));
        }
        let offset = i64::try_from(self.offset)
            .map_err(|_| OrmError::compile("pagination offset exceeds i64::MAX"))?;
        let limit = i64::try_from(self.limit)
            .map_err(|_| OrmError::compile("pagination limit exceeds i64::MAX"))?;
        Ok((offset, limit))
    }
}
