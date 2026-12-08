//! The typed refusals of the SQL DDL reader.

/// Why the SQL DDL reader refused a script.
///
/// Every refusal names the byte offset in the script of the token it is
/// about, so a caller can point at the place. The reader stops at the
/// first refusal in source order, so the refusal of a script is
/// deterministic.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SqlDdlError {
    /// The text is not `PostgreSQL` 17 syntax (the `gram.y` grammar,
    /// including its tokens: an unterminated literal is refused here), or a
    /// statement the reader reads has a value out of the range `PostgreSQL`
    /// accepts.
    #[error("SQL syntax error at byte {offset}: expected {expected}, found {found}")]
    Syntax {
        /// The byte offset of the token found.
        offset: usize,
        /// What the grammar expects there.
        expected: &'static str,
        /// The token found, as written, or `end of input`.
        found: String,
    },
    /// A `PostgreSQL` feature the reader does not carry, named.
    #[error("SQL feature not read at byte {offset}: {feature}")]
    Unsupported {
        /// The byte offset of the token that introduces the feature.
        offset: usize,
        /// The feature, named as `PostgreSQL` documents it.
        feature: String,
    },
    /// A column type that is neither a built-in type nor a type the script
    /// declared before it.
    #[error("unknown SQL type {name:?} at byte {offset}")]
    UnknownType {
        /// The byte offset of the type name.
        offset: usize,
        /// The type name as resolved.
        name: String,
    },
    /// A table the script has not declared at that point.
    #[error("unknown SQL table {name:?} at byte {offset}")]
    UnknownTable {
        /// The byte offset of the table name.
        offset: usize,
        /// The table name as resolved.
        name: String,
    },
    /// A column its table does not declare.
    #[error("table {table:?} has no column {column:?} (byte {offset})")]
    UnknownColumn {
        /// The byte offset of the column name.
        offset: usize,
        /// The table.
        table: String,
        /// The column.
        column: String,
    },
    /// A foreign key whose referenced columns are not exactly the columns
    /// of a primary key or unique key of the referenced table.
    #[error(
        "table {table:?} has no primary or unique key on {columns:?} for the foreign key at byte {offset}"
    )]
    NoMatchingKey {
        /// The byte offset of the referenced table's name.
        offset: usize,
        /// The referenced table.
        table: String,
        /// The referenced columns, in the order the foreign key pairs
        /// them; empty when the reference names none and the table has no
        /// primary key.
        columns: Vec<String>,
    },
    /// A key part of a type with no B-tree equality (`json`), which
    /// `PostgreSQL` refuses to index.
    #[error("table {table:?} column {column:?} of type {ty} cannot be a key part (byte {offset})")]
    NoKeyEquality {
        /// The byte offset of the column name in the key.
        offset: usize,
        /// The table.
        table: String,
        /// The column.
        column: String,
        /// The column's type, as `PostgreSQL` names it.
        ty: String,
    },
    /// A foreign-key column whose type `PostgreSQL` cannot compare with the
    /// type of the key column it references.
    #[error("{mismatch} (byte {offset})")]
    IncomparableTypes {
        /// The byte offset of the foreign-key column's name.
        offset: usize,
        /// The two columns and their types, boxed to keep the error small.
        mismatch: Box<TypeMismatch>,
    },
    /// A name declared twice where `PostgreSQL` refuses a second
    /// declaration, or two declarations that conflict.
    #[error("duplicate SQL {what} {name:?} at byte {offset}")]
    Duplicate {
        /// The byte offset of the second declaration.
        offset: usize,
        /// What kind of name: `table`, `column`, `type`, `constraint`,
        /// `primary key`, `enum label`, `DEFAULT`, `NULL declaration`.
        what: &'static str,
        /// The name declared twice.
        name: String,
    },
}

impl SqlDdlError {
    /// The byte offset in the script the refusal names.
    #[must_use]
    pub const fn offset(&self) -> usize {
        match self {
            Self::Syntax { offset, .. }
            | Self::Unsupported { offset, .. }
            | Self::UnknownType { offset, .. }
            | Self::UnknownTable { offset, .. }
            | Self::UnknownColumn { offset, .. }
            | Self::NoMatchingKey { offset, .. }
            | Self::NoKeyEquality { offset, .. }
            | Self::IncomparableTypes { offset, .. }
            | Self::Duplicate { offset, .. } => *offset,
        }
    }

    /// The refusal's variant name, which tests and reports compare.
    #[must_use]
    pub const fn class(&self) -> &'static str {
        match self {
            Self::Syntax { .. } => "Syntax",
            Self::Unsupported { .. } => "Unsupported",
            Self::UnknownType { .. } => "UnknownType",
            Self::UnknownTable { .. } => "UnknownTable",
            Self::UnknownColumn { .. } => "UnknownColumn",
            Self::NoMatchingKey { .. } => "NoMatchingKey",
            Self::NoKeyEquality { .. } => "NoKeyEquality",
            Self::IncomparableTypes { .. } => "IncomparableTypes",
            Self::Duplicate { .. } => "Duplicate",
        }
    }
}

/// A foreign-key column and the key column it references, with types
/// `PostgreSQL` cannot compare.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeMismatch {
    /// The foreign-key column.
    pub column: String,
    /// Its type, as `PostgreSQL` names it.
    pub ty: String,
    /// The referenced table.
    pub target_table: String,
    /// The referenced key column.
    pub target_column: String,
    /// Its type, as `PostgreSQL` names it.
    pub target_ty: String,
}

impl std::fmt::Display for TypeMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "foreign-key column {:?} of type {} cannot reference {:?} column {:?} of type {}",
            self.column, self.ty, self.target_table, self.target_column, self.target_ty
        )
    }
}
