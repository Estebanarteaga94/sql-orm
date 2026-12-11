use sql_orm_core::OrmError;
use std::collections::BTreeSet;

/// Positional binding rules shared by raw statements and checked SELECT literals.
#[derive(Default)]
pub(crate) struct ParameterIndices(BTreeSet<usize>);

impl ParameterIndices {
    /// Records the decimal suffix of an `@Pn` reference.
    pub fn record(&mut self, digits: &str) -> Result<(), OrmError> {
        let index = digits
            .parse::<usize>()
            .map_err(|_| OrmError::compile("raw SQL placeholder index is larger than supported"))?;
        if index == 0 {
            return Err(OrmError::compile("raw SQL placeholders must start at @P1"));
        }
        self.0.insert(index);
        Ok(())
    }

    /// On a mismatch, locate the first gap or reference beyond the supplied arguments.
    #[cfg(feature = "static-sql")]
    pub(crate) fn offending_index(&self, supplied: usize) -> Option<usize> {
        self.0
            .iter()
            .copied()
            .zip(1..)
            .find_map(|(actual, expected)| {
                (actual != expected || actual > supplied).then_some(actual)
            })
    }

    pub fn validate_count(&self, supplied: usize) -> Result<(), OrmError> {
        let expected = self.0.last().copied().unwrap_or(0);
        if expected != self.0.len() {
            return Err(OrmError::compile(format!(
                "raw SQL placeholders must be continuous from @P1 to @P{expected}"
            )));
        }
        if expected != supplied {
            return Err(OrmError::compile(format!(
                "raw SQL parameter count mismatch: SQL expects {expected} parameter(s), received {supplied}"
            )));
        }
        Ok(())
    }
}

/// Checks the positional bindings in raw SQL without restricting its grammar.
pub fn validate_raw_sql_parameters(sql: &str, param_count: usize) -> Result<(), OrmError> {
    let bytes = sql.as_bytes();
    let mut index = 0;
    let mut placeholders = ParameterIndices::default();

    while index + 2 < bytes.len() {
        if let Some(next_index) = skip_sql_non_code(bytes, index) {
            index = next_index;
            continue;
        }

        if bytes[index] == b'@' && bytes[index + 1] == b'P' && bytes[index + 2].is_ascii_digit() {
            index += 2;
            let start = index;

            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }

            placeholders.record(&sql[start..index])?;
            continue;
        }

        index += 1;
    }

    placeholders.validate_count(param_count)
}

fn skip_sql_non_code(bytes: &[u8], index: usize) -> Option<usize> {
    match bytes[index] {
        b'\'' => Some(skip_quoted_string(bytes, index)),
        b'[' => Some(skip_bracket_identifier(bytes, index)),
        b'"' => Some(skip_double_quoted_identifier(bytes, index)),
        b'-' if index + 1 < bytes.len() && bytes[index + 1] == b'-' => {
            Some(skip_line_comment(bytes, index))
        }
        b'/' if index + 1 < bytes.len() && bytes[index + 1] == b'*' => {
            Some(skip_block_comment(bytes, index))
        }
        _ => None,
    }
}

fn skip_quoted_string(bytes: &[u8], mut index: usize) -> usize {
    index += 1;
    while index < bytes.len() {
        if bytes[index] == b'\'' {
            index += 1;
            if index < bytes.len() && bytes[index] == b'\'' {
                index += 1;
                continue;
            }
            break;
        }
        index += 1;
    }
    index
}

fn skip_bracket_identifier(bytes: &[u8], mut index: usize) -> usize {
    index += 1;
    while index < bytes.len() {
        if bytes[index] == b']' {
            index += 1;
            if index < bytes.len() && bytes[index] == b']' {
                index += 1;
                continue;
            }
            break;
        }
        index += 1;
    }
    index
}

fn skip_double_quoted_identifier(bytes: &[u8], mut index: usize) -> usize {
    index += 1;
    while index < bytes.len() {
        if bytes[index] == b'"' {
            index += 1;
            if index < bytes.len() && bytes[index] == b'"' {
                index += 1;
                continue;
            }
            break;
        }
        index += 1;
    }
    index
}

fn skip_line_comment(bytes: &[u8], mut index: usize) -> usize {
    index += 2;
    while index < bytes.len() && !matches!(bytes[index], b'\n' | b'\r') {
        index += 1;
    }
    index
}

fn skip_block_comment(bytes: &[u8], mut index: usize) -> usize {
    index += 2;
    while index + 1 < bytes.len() {
        if bytes[index] == b'*' && bytes[index + 1] == b'/' {
            return index + 2;
        }
        index += 1;
    }
    bytes.len()
}
