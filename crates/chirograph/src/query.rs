use super::*;
#[path = "query/fragments.rs"]
mod fragments;
pub use fragments::*;

pub const MAX_QUERY_TEXT_BYTES: u32 = 64 * 1024;

pub const MAX_QUERY_PAGE_BYTES: u32 = 512 * 1024;

/// QueryV2: each bound cell is one RDF 1.2 N-Triples term. A blank label
/// belongs to the whole addressed result, not to one page. None is unbound.
pub type QueryRow = Vec<Option<String>>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryRequest {
    pub session: ProjectionSession,
    pub query: String,
    pub offset: u64,
    pub result: Option<ContentHash>,
    pub max_bytes: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept: Option<QueryTransfer>,
}

impl QueryRequest {
    pub fn first(session: ProjectionSession, query: impl Into<String>) -> Self {
        Self {
            session,
            query: query.into(),
            offset: 0,
            result: None,
            max_bytes: 0,
            accept: None,
        }
    }

    pub fn next(&self, previous: &QueryResponse) -> Option<Self> {
        previous.next_offset().map(|offset| Self {
            offset,
            result: Some(previous.result),
            accept: self.accept.map(|_| QueryTransfer::QueryV3 { byte: 0 }),
            ..self.clone()
        })
    }

    pub fn validate_page(&self, page: &QueryResponse) -> Result<(), &'static str> {
        if page.session != self.session {
            return Err("the query page belongs to another session");
        }
        if page.offset != self.offset {
            return Err("the query page starts at another row");
        }
        if self.result.is_some_and(|expected| expected != page.result) {
            return Err("the result changed since the earlier pages");
        }
        let end = page.offset.checked_add(page.rows.len() as u64);
        if end.is_none_or(|end| end > page.total_rows) {
            return Err("the query page exceeds the result's row count");
        }
        if page.rows.is_empty() && (page.offset != 0 || page.total_rows != 0) {
            return Err("the query page made no progress");
        }
        let mut remaining = self.page_bytes() as usize;
        for row in &page.rows {
            if row.len() != page.variables.len() {
                return Err("the query row width differs from its variables");
            }
            remaining = remaining
                .checked_sub(row_bytes(row))
                .ok_or("the query page exceeds its byte limit")?;
        }
        Ok(())
    }

    pub fn digest(&self) -> ContentHash {
        ContentHash::of(self.query.as_bytes())
    }

    pub fn text_within_bound(&self) -> bool {
        self.query.len() <= MAX_QUERY_TEXT_BYTES as usize
    }

    pub fn page_bytes(&self) -> u32 {
        match self.max_bytes {
            0 => MAX_QUERY_PAGE_BYTES,
            asked => asked.min(MAX_QUERY_PAGE_BYTES),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryResponse {
    pub session: ProjectionSession,
    pub variables: Vec<String>,
    pub rows: Vec<QueryRow>,
    pub offset: u64,
    pub total_rows: u64,
    pub result: ContentHash,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryPageError {
    ResultChanged,
    OffsetPastEnd { offset: u64, total_rows: u64 },
    RowExceedsPage { row: u64, bytes: usize, page: u32 },
}

impl fmt::Display for QueryPageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ResultChanged => f.write_str("the result changed since the earlier pages"),
            Self::OffsetPastEnd { offset, total_rows } => {
                write!(f, "offset {offset} is past the result's {total_rows} rows")
            },
            Self::RowExceedsPage { row, bytes, page } => {
                write!(
                    f,
                    "row {row} encodes to {bytes} bytes, over the {page}-byte page"
                )
            },
        }
    }
}

impl std::error::Error for QueryPageError {}

pub struct PreparedQueryResult {
    variables: Vec<String>,
    rows: Vec<QueryRow>,
    address: ContentHash,
    fragment: Option<(u64, String)>,
}

impl PreparedQueryResult {
    pub fn new(variables: Vec<String>, rows: Vec<QueryRow>) -> Self {
        let address = QueryResponse::address(&variables, &rows);
        Self {
            variables,
            rows,
            address,
            fragment: None,
        }
    }

    pub fn page(&self, request: &QueryRequest) -> Result<QueryResponse, QueryPageError> {
        QueryResponse::page_at(request, self.variables.clone(), &self.rows, self.address)
    }
}

fn row_bytes(row: &QueryRow) -> usize {
    serde_json::to_vec(row)
        .expect("strings always encode")
        .len()
        + 1
}

#[cfg(test)]
std::thread_local! {
    static WHOLE_ENCODINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn result_address(variables: &[String], rows: impl Serialize) -> ContentHash {
    #[cfg(test)]
    WHOLE_ENCODINGS.set(WHOLE_ENCODINGS.get() + 1);
    let mut hash = blake3::Hasher::new();
    hash.update(b"chirograph.query/v2\0");
    serde_json::to_writer(&mut hash, &(variables, rows)).expect("strings always encode");
    ContentHash(*hash.finalize().as_bytes())
}

impl QueryResponse {
    pub fn address(variables: &[String], rows: &[QueryRow]) -> ContentHash {
        result_address(variables, rows)
    }

    pub fn page(
        request: &QueryRequest,
        variables: Vec<String>,
        rows: &[QueryRow],
    ) -> Result<Self, QueryPageError> {
        let result = Self::address(&variables, rows);
        Self::page_at(request, variables, rows, result)
    }

    fn page_at(
        request: &QueryRequest,
        variables: Vec<String>,
        rows: &[QueryRow],
        result: ContentHash,
    ) -> Result<Self, QueryPageError> {
        if request.result.is_some_and(|earlier| earlier != result) {
            return Err(QueryPageError::ResultChanged);
        }
        let total_rows = rows.len() as u64;
        let start = usize::try_from(request.offset)
            .ok()
            .filter(|start| *start < rows.len() || (*start == 0 && rows.is_empty()))
            .ok_or(QueryPageError::OffsetPastEnd {
                offset: request.offset,
                total_rows,
            })?;
        let page = request.page_bytes();
        let mut used = 0usize;
        let mut taken = Vec::new();
        for (index, row) in rows[start..].iter().enumerate() {
            let bytes = row_bytes(row);
            if used + bytes > page as usize {
                if taken.is_empty() {
                    return Err(QueryPageError::RowExceedsPage {
                        row: (start + index) as u64,
                        bytes,
                        page,
                    });
                }
                break;
            }
            used += bytes;
            taken.push(row.clone());
        }
        Ok(Self {
            session: request.session.clone(),
            variables,
            rows: taken,
            offset: request.offset,
            total_rows,
            result,
        })
    }

    pub fn append_to(
        self,
        variables: &mut Vec<String>,
        rows: &mut Vec<QueryRow>,
        total: &mut Option<u64>,
    ) -> Result<(), &'static str> {
        if self.offset != rows.len() as u64 {
            return Err("the query page does not follow the accumulated rows");
        }
        if total.is_some_and(|expected| expected != self.total_rows || *variables != self.variables)
        {
            return Err("the query result changed its row count or variables");
        }
        if self.next_offset().is_none() {
            let complete: Vec<_> = rows.iter().chain(&self.rows).collect();
            if result_address(&self.variables, &complete) != self.result {
                return Err("the assembled rows do not match the query result address");
            }
        }
        if total.is_none() {
            *variables = self.variables;
            *total = Some(self.total_rows);
        }
        rows.extend(self.rows);
        Ok(())
    }

    pub fn next_offset(&self) -> Option<u64> {
        if self.rows.is_empty() {
            return None;
        }
        let end = self.offset.checked_add(self.rows.len() as u64)?;
        (end < self.total_rows).then_some(end)
    }
}

#[cfg(test)]
#[path = "query_tests.rs"]
mod tests;
