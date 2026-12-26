use super::{
    file_source_filter_matches, validate_source_query, ColumnId, InMemoryTable, IndexProgress, Row,
    RowCount, RowId, RowIndex, RowVisitor, ScanDirection, ScanProgress, ScanRequest, SchemaDelta,
    SourceFilter, SourceFilterScope, SourceGeneration, SourceQuery, TableDefinition, TableStore,
};

/// Applies file source filters and limits on demand for direct previews.
pub(crate) struct PreviewSourceStore {
    base: Box<dyn TableStore>,
    definition: TableDefinition,
    query: SourceQuery,
    requests: Vec<crate::ingest::SourceFilterRequest>,
    rows: Vec<Row>,
    next: usize,
    complete: bool,
    exposed_column_count: usize,
}

impl PreviewSourceStore {
    pub(crate) fn new(
        base: Box<dyn TableStore>,
        definition: TableDefinition,
        mut query: SourceQuery,
        requests: Vec<crate::ingest::SourceFilterRequest>,
        exposed_column_count: usize,
    ) -> anyhow::Result<Self> {
        query.filters.retain(|filter| !matches!(filter.scope, SourceFilterScope::Column(column) if column.ordinal == u32::MAX));
        validate_source_query(&definition, &query)?;
        for request in &requests {
            SourceFilter {
                scope: SourceFilterScope::WholeRecord,
                operator: request.operator,
                operand: request.operand.clone(),
            }
            .validate()?;
        }
        if !query.order_by.is_empty() {
            anyhow::bail!(
                "source sorting is unavailable for streaming delimited and structured files"
            );
        }
        Ok(Self {
            base,
            definition,
            query,
            requests,
            rows: Vec::new(),
            next: 0,
            complete: false,
            exposed_column_count,
        })
    }

    fn expose_columns(
        &mut self,
        present_columns: Vec<usize>,
        delta: &mut SchemaDelta,
    ) -> anyhow::Result<()> {
        let Some(last) = present_columns.into_iter().max() else {
            return Ok(());
        };
        let required_columns = last
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("preview column count overflow"))?;
        if self.exposed_column_count < required_columns {
            delta.added_columns.extend(
                self.definition
                    .columns
                    .get(self.exposed_column_count..required_columns)
                    .ok_or_else(|| anyhow::anyhow!("preview row exceeds schema width"))?
                    .iter()
                    .cloned(),
            );
            self.exposed_column_count = required_columns;
        }
        Ok(())
    }

    fn request_resolved(&self, request: &crate::ingest::SourceFilterRequest) -> bool {
        if request.column == "*" {
            return true;
        }
        if self
            .definition
            .columns
            .iter()
            .enumerate()
            .any(|(index, _)| {
                self.definition.canonical_column_key(index).as_deref() == Some(&request.column)
            })
        {
            return true;
        }
        self.definition
            .columns
            .iter()
            .filter(|column| column.display_name == request.column)
            .count()
            == 1
    }

    fn requests_resolved(&self) -> bool {
        self.requests
            .iter()
            .all(|request| self.request_resolved(request))
    }

    fn validate_requests(&self) -> anyhow::Result<()> {
        for request in &self.requests {
            let canonical = self
                .definition
                .columns
                .iter()
                .enumerate()
                .any(|(index, _)| {
                    self.definition.canonical_column_key(index).as_deref() == Some(&request.column)
                });
            let display_matches = self
                .definition
                .columns
                .iter()
                .filter(|column| column.display_name == request.column)
                .count();
            anyhow::ensure!(
                canonical || display_matches <= 1,
                "source operation column '{}' is ambiguous",
                request.column
            );
            anyhow::ensure!(
                self.request_resolved(request),
                "source operation column '{}' was not found",
                request.column
            );
        }
        Ok(())
    }
}

impl TableStore for PreviewSourceStore {
    fn present_columns(&self, row: RowId) -> Option<Vec<usize>> {
        self.base.present_columns(row)
    }

    fn generation(&self) -> SourceGeneration {
        self.definition.generation
    }
    fn column_count(&self) -> usize {
        self.exposed_column_count
    }
    fn is_live_input(&self) -> bool {
        self.base.is_live_input()
    }
    fn row_count(&self) -> RowCount {
        if self.complete {
            RowCount::Exact(self.rows.len())
        } else if self.requests.is_empty() {
            match self.base.row_count() {
                RowCount::Exact(count) => RowCount::Exact(count.min(self.query.limit.get())),
                _ => RowCount::AtLeast(self.rows.len()),
            }
        } else {
            RowCount::AtLeast(self.rows.len())
        }
    }
    fn row(&mut self, index: RowIndex) -> anyhow::Result<Option<Row>> {
        self.ensure_indexed_through(index)?;
        Ok(self.rows.get(index.0).cloned())
    }
    fn ensure_indexed_through(&mut self, index: RowIndex) -> anyhow::Result<IndexProgress> {
        let mut delta = SchemaDelta::default();
        let mut bytes_scanned = 0_u64;
        while !self.complete && (self.rows.len() <= index.0 || !self.requests_resolved()) {
            if self.rows.len() >= self.query.limit.get() && self.requests_resolved() {
                self.complete = true;
                break;
            }
            let progress = self.base.ensure_indexed_through(RowIndex(self.next))?;
            self.definition.apply_delta(progress.schema_delta.clone())?;
            bytes_scanned = bytes_scanned
                .checked_add(progress.bytes_scanned)
                .ok_or_else(|| anyhow::anyhow!("preview byte count overflow"))?;
            let Some(row) = self.base.row(RowIndex(self.next))? else {
                self.validate_requests()?;
                self.complete = true;
                break;
            };
            self.next = crate::table::next_row_index(self.next)?;
            let mut matches = true;
            for request in &self.requests {
                let scope = if request.column == "*" {
                    SourceFilterScope::WholeRecord
                } else {
                    let canonical = self
                        .definition
                        .columns
                        .iter()
                        .enumerate()
                        .find(|(index, _)| {
                            self.definition.canonical_column_key(*index).as_deref()
                                == Some(&request.column)
                        })
                        .map(|(_, column)| column.id);
                    let column = if let Some(column) = canonical {
                        column
                    } else {
                        let columns = self
                            .definition
                            .columns
                            .iter()
                            .filter(|column| column.display_name == request.column)
                            .collect::<Vec<_>>();
                        anyhow::ensure!(
                            columns.len() <= 1,
                            "source operation column '{}' is ambiguous",
                            request.column
                        );
                        columns.first().map_or(
                            ColumnId {
                                generation: self.generation(),
                                ordinal: u32::MAX,
                            },
                            |column| column.id,
                        )
                    };
                    SourceFilterScope::Column(column)
                };
                let filter = SourceFilter {
                    scope,
                    operator: request.operator,
                    operand: request.operand.clone(),
                };
                matches &= file_source_filter_matches(&filter, &row);
            }
            if matches {
                if self.rows.len() < self.query.limit.get() {
                    let present_columns = self
                        .base
                        .present_columns(row.id)
                        .unwrap_or_else(|| (0..row.cells.len()).collect());
                    self.expose_columns(present_columns, &mut delta)?;
                    delta
                        .widened_types
                        .extend(progress.schema_delta.widened_types);
                    self.rows.push(row);
                }
                if self.rows.len() >= self.query.limit.get() && self.requests_resolved() {
                    self.complete = true;
                }
            } else if self.rows.len() >= self.query.limit.get() && self.requests_resolved() {
                self.complete = true;
            }
        }
        delta.completed = self.complete;
        Ok(IndexProgress {
            row_count: self.row_count(),
            schema_delta: delta,
            bytes_scanned,
        })
    }
    fn scan_rows(
        &mut self,
        request: ScanRequest,
        visitor: &mut dyn RowVisitor,
    ) -> anyhow::Result<ScanProgress> {
        let mut next = Some(request.start);
        let mut visited = 0;
        for count in 1..=request.max_rows {
            let Some(index) = next else {
                break;
            };
            let Some(row) = self.row(index)? else {
                next = None;
                break;
            };
            visited = count;
            next = match request.direction {
                ScanDirection::Forward => index.0.checked_add(1).map(RowIndex),
                ScanDirection::Reverse => index.0.checked_sub(1).map(RowIndex),
            };
            if visitor.visit(index, &row).is_break() {
                break;
            }
        }
        Ok(ScanProgress {
            visited,
            next,
            reached_end: next.is_none(),
        })
    }
    fn materialize(&mut self) -> anyhow::Result<InMemoryTable> {
        self.ensure_indexed_through(RowIndex(usize::MAX))?;
        InMemoryTable::from_rows(self.generation(), self.rows.clone())
    }
    fn active_source_query(&self) -> Option<&SourceQuery> {
        Some(&self.query)
    }

    fn has_source_filters(&self) -> bool {
        !self.requests.is_empty()
    }
}
