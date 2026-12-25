use std::borrow::Cow;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::ingest::StructuredPath;

#[expect(
    clippy::as_conversions,
    reason = "All supported Rust targets have at most 64-bit pointers, so row indices and byte counts fit in u64."
)]
pub(crate) fn size_u64(value: usize) -> u64 {
    value as u64
}

pub(crate) fn one_based(index: usize) -> u128 {
    u128::from(size_u64(index)) + 1
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "Mixed numeric comparisons and profiles use the same nearest representable f64 as parsed decimal cells."
)]
pub(crate) fn numeric_float(value: i64) -> f64 {
    value as f64
}

pub(crate) fn next_row_index(index: usize) -> anyhow::Result<usize> {
    index
        .checked_add(1)
        .ok_or_else(|| anyhow::anyhow!("row index overflow"))
}

static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RowIndex(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ColumnIndex(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceGeneration(pub u64);

impl SourceGeneration {
    pub fn new() -> Self {
        Self(NEXT_GENERATION.fetch_add(1, Ordering::Relaxed))
    }
}

impl Default for SourceGeneration {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RowId {
    pub generation: SourceGeneration,
    pub ordinal: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ColumnId {
    pub generation: SourceGeneration,
    pub ordinal: u32,
}

impl ColumnId {
    #[expect(
        clippy::as_conversions,
        reason = "The supported desktop targets all have at least 32-bit pointers."
    )]
    pub(crate) fn index(self) -> usize {
        self.ordinal as usize
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum CellValue {
    Null,
    Boolean(bool),
    Integer(i64),
    Float(f64),
    Text(String),
    Binary(Vec<u8>),
    Json(String),
}

impl CellValue {
    #[must_use]
    pub fn display(&self) -> Cow<'_, str> {
        match self {
            Self::Null => Cow::Borrowed(""),
            Self::Boolean(value) => Cow::Borrowed(if *value { "true" } else { "false" }),
            Self::Integer(value) => Cow::Owned(value.to_string()),
            Self::Float(value) => Cow::Owned(value.to_string()),
            Self::Text(value) | Self::Json(value) => Cow::Borrowed(value),
            Self::Binary(value) => String::from_utf8_lossy(value),
        }
    }

    #[must_use]
    pub fn logical_type(&self) -> LogicalType {
        match self {
            Self::Null => LogicalType::Null,
            Self::Boolean(_) => LogicalType::Boolean,
            Self::Integer(_) => LogicalType::Integer,
            Self::Float(_) => LogicalType::Float,
            Self::Text(_) => LogicalType::Text,
            Self::Binary(_) => LogicalType::Binary,
            Self::Json(_) => LogicalType::Structured,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: RowId,
    pub cells: Vec<CellValue>,
}

impl Row {
    #[must_use]
    pub fn new(id: RowId, cells: Vec<CellValue>) -> Self {
        Self { id, cells }
    }

    pub fn from_text(generation: SourceGeneration, ordinal: usize, cells: Vec<String>) -> Self {
        Self::new(
            RowId {
                generation,
                ordinal: crate::table::size_u64(ordinal),
            },
            cells.into_iter().map(CellValue::Text).collect(),
        )
    }

    #[must_use]
    pub fn display_cells(&self) -> Vec<String> {
        self.cells
            .iter()
            .map(|cell| cell.display().into_owned())
            .collect()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LogicalType {
    #[default]
    Unknown,
    Null,
    Boolean,
    Integer,
    Float,
    Text,
    Binary,
    Structured,
    Mixed,
}

impl LogicalType {
    #[must_use]
    pub fn widen(self, next: Self) -> Self {
        use LogicalType::{Float, Integer, Mixed, Null, Unknown};
        match (self, next) {
            (Unknown | Null, value) | (value, Unknown | Null) => value,
            (Integer, Float) | (Float, Integer) => Float,
            (left, right) if left == right => left,
            _ => Mixed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeOrigin {
    Declared,
    Inferred,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ColumnSourceIdentity {
    Delimited {
        ordinal: usize,
        name: Option<String>,
    },
    StructuredPath(StructuredPath),
    ObjectKey,
    Positional(usize),
    RelationColumn {
        relation: String,
        ordinal: usize,
        name: String,
    },
}

impl ColumnSourceIdentity {
    #[must_use]
    pub fn canonical_key(&self) -> Option<&str> {
        match self {
            Self::StructuredPath(path) => Some(path.as_str()),
            Self::ObjectKey => Some("@key"),
            Self::Delimited { .. } | Self::Positional(_) | Self::RelationColumn { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnDefinition {
    pub id: ColumnId,
    pub source_identity: ColumnSourceIdentity,
    pub display_name: String,
    pub source_declared_type: Option<String>,
    pub source_type: LogicalType,
    pub type_origin: TypeOrigin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaState {
    Provisional,
    Complete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeWidening {
    pub column: ColumnId,
    pub source_type: LogicalType,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SchemaDelta {
    pub added_columns: Vec<ColumnDefinition>,
    pub widened_types: Vec<TypeWidening>,
    pub completed: bool,
}

impl SchemaDelta {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.added_columns.is_empty() && self.widened_types.is_empty() && !self.completed
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationMetadata {
    pub name: String,
    pub display_name: String,
    pub header_visible: bool,
}

impl RelationMetadata {
    pub fn implicit(display_name: impl Into<String>, header_visible: bool) -> Self {
        Self {
            name: "table".to_owned(),
            display_name: display_name.into(),
            header_visible,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableDefinition {
    pub generation: SourceGeneration,
    pub columns: Vec<ColumnDefinition>,
    pub schema_state: SchemaState,
    pub relation: RelationMetadata,
}

impl TableDefinition {
    pub fn canonical_column_key(&self, index: usize) -> Option<String> {
        let column = self.columns.get(index)?;
        match &column.source_identity {
            ColumnSourceIdentity::RelationColumn { name, .. } => {
                let matches = self
                    .columns
                    .iter()
                    .filter(|candidate| {
                        matches!(
                            &candidate.source_identity,
                            ColumnSourceIdentity::RelationColumn {
                                name: candidate_name,
                                ..
                            } if candidate_name == name
                        )
                    })
                    .count();
                if matches == 1 {
                    Some(name.clone())
                } else {
                    let occurrence = self
                        .columns
                        .get(..=index)?
                        .iter()
                        .filter(|candidate| {
                            matches!(
                                &candidate.source_identity,
                                ColumnSourceIdentity::RelationColumn {
                                    name: candidate_name,
                                    ..
                                } if candidate_name == name
                            )
                        })
                        .count();
                    Some(format!("{name}#{occurrence}"))
                }
            }
            _ => column
                .source_identity
                .canonical_key()
                .map(ToOwned::to_owned),
        }
    }

    /// # Errors
    /// Returns an error if the delta references incompatible columns or a different generation.
    pub fn apply_delta(&mut self, delta: SchemaDelta) -> anyhow::Result<()> {
        for (offset, column) in delta.added_columns.iter().enumerate() {
            let expected_ordinal = self.columns.len().saturating_add(offset);
            if column.id.generation != self.generation
                || column.id.index() != expected_ordinal
                || self.columns.iter().any(|current| current.id == column.id)
            {
                anyhow::bail!("schema delta is not append-only for the active generation");
            }
        }
        self.columns.extend(delta.added_columns);
        for widening in delta.widened_types {
            let Some(column) = self
                .columns
                .iter_mut()
                .find(|column| column.id == widening.column)
            else {
                anyhow::bail!("schema delta widens an unknown column");
            };
            column.source_type = column.source_type.widen(widening.source_type);
        }
        if delta.completed {
            self.schema_state = SchemaState::Complete;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_values_keep_null_empty_and_native_kinds_distinct() {
        let values = [
            CellValue::Null,
            CellValue::Text(String::new()),
            CellValue::Boolean(true),
            CellValue::Integer(2),
            CellValue::Float(2.5),
            CellValue::Text("2".to_owned()),
            CellValue::Binary(b"bin".to_vec()),
            CellValue::Json("[1,2]".to_owned()),
        ];
        assert_ne!(values[0], values[1]);
        assert_eq!(values[0].display(), "");
        assert_eq!(values[1].display(), "");
        assert_eq!(values[2].display(), "true");
        assert_eq!(values[3].logical_type(), LogicalType::Integer);
        assert_eq!(values[4].logical_type(), LogicalType::Float);
        assert_eq!(values[5].logical_type(), LogicalType::Text);
        assert_eq!(values[6].logical_type(), LogicalType::Binary);
        assert_eq!(values[7].logical_type(), LogicalType::Structured);
    }

    #[test]
    fn source_generations_scope_row_and_column_ids() {
        let first = SourceGeneration::new();
        let second = SourceGeneration::new();
        assert_ne!(first, second);
        assert_ne!(
            RowId {
                generation: first,
                ordinal: 0
            },
            RowId {
                generation: second,
                ordinal: 0
            }
        );
    }

    #[test]
    fn schema_delta_columns_must_have_contiguous_append_ordinals() {
        let generation = SourceGeneration::new();
        let column = |ordinal| ColumnDefinition {
            id: ColumnId {
                generation,
                ordinal,
            },
            source_identity: ColumnSourceIdentity::Positional(usize::try_from(ordinal).unwrap()),
            display_name: format!("c{ordinal}"),
            source_declared_type: None,
            source_type: LogicalType::Text,
            type_origin: TypeOrigin::Inferred,
        };
        let mut definition = TableDefinition {
            generation,
            columns: vec![column(0)],
            schema_state: SchemaState::Provisional,
            relation: RelationMetadata::implicit("test", true),
        };

        let error = definition
            .apply_delta(SchemaDelta {
                added_columns: vec![column(2)],
                ..SchemaDelta::default()
            })
            .expect_err("non-contiguous ordinal");

        assert!(error.to_string().contains("append-only"));
        assert_eq!(definition.columns, [column(0)]);
    }
}
