//! A V2 request can offer V3. An old peer ignores the offer, and an old
//! requester never receives fragments. Each continuation is a fresh request
//! for the same query, result and row. Bytes index the canonical JSON row.
//! Fragments never stand for rows or for complete RDF terms.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum QueryTransfer {
    QueryV3 { byte: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryFragment {
    pub session: ProjectionSession,
    pub result: ContentHash,
    pub variables: Vec<String>,
    pub total_rows: u64,
    pub row: u64,
    pub byte: u64,
    pub length: u64,
    pub text: String,
}

pub enum QueryDelivery {
    Page(QueryResponse),
    Fragment(QueryFragment),
}

impl QueryRequest {
    pub fn accepting_fragments(mut self) -> Self {
        self.accept = Some(QueryTransfer::QueryV3 { byte: 0 });
        self
    }
    pub fn fragment_byte(&self) -> Option<u64> {
        self.accept.map(|QueryTransfer::QueryV3 { byte }| byte)
    }
}

impl PreparedQueryResult {
    /// Cache just the current oversized row. Re-serializing it for every
    /// continuation would make sending one long string quadratic.
    pub fn delivery(&mut self, ask: &QueryRequest) -> Result<QueryDelivery, String> {
        let byte = ask.fragment_byte().unwrap_or(0);
        if byte == 0 {
            match self.page(ask) {
                Ok(page) => return Ok(QueryDelivery::Page(page)),
                Err(QueryPageError::RowExceedsPage { .. }) if ask.accept.is_some() => {},
                Err(e) => return Err(e.to_string()),
            }
        } else if ask.result != Some(self.address) {
            return Err("missing or changed result address".into());
        }
        if self
            .fragment
            .as_ref()
            .is_none_or(|(row, _)| *row != ask.offset)
        {
            let row = usize::try_from(ask.offset)
                .ok()
                .and_then(|i| self.rows.get(i))
                .ok_or("invalid fragment row")?;
            if row.len() != self.variables.len() {
                return Err("invalid row width".into());
            }
            self.fragment = Some((
                ask.offset,
                serde_json::to_string(row).expect("strings encode"),
            ));
        }
        let text = &self.fragment.as_ref().unwrap().1;
        let rest = usize::try_from(byte)
            .ok()
            .and_then(|i| text.get(i..))
            .ok_or("invalid fragment offset")?;
        let mut budget = ask.page_bytes().saturating_sub(3) as usize;
        let mut n = 0;
        for c in rest.chars() {
            let width = match c {
                '\\' | '"' => 2,
                _ => c.len_utf8(),
            };
            let Some(remaining) = budget.checked_sub(width) else {
                break;
            };
            budget = remaining;
            n += c.len_utf8();
        }
        if n == 0 {
            return Err("page too small or fragment past end".into());
        }
        Ok(QueryDelivery::Fragment(QueryFragment {
            session: ask.session.clone(),
            result: self.address,
            variables: self.variables.clone(),
            total_rows: self.rows.len() as u64,
            row: ask.offset,
            byte,
            length: text.len() as u64,
            text: rest[..n].to_owned(),
        }))
    }
}

#[derive(Default)]
pub struct QueryAssembly {
    partial: Option<QueryFragment>,
}
pub enum QueryStep {
    More(QueryRequest),
    Page(QueryResponse),
}
impl QueryAssembly {
    /// Validate before appending. Only the last fragment can return a row.
    /// As for V2, append_to checks the digest over the completed result.
    pub fn receive(
        &mut self,
        ask: &QueryRequest,
        delivery: QueryDelivery,
    ) -> Result<QueryStep, &'static str> {
        let QueryDelivery::Fragment(f) = delivery else {
            let QueryDelivery::Page(page) = delivery else {
                unreachable!()
            };
            if self.partial.is_some() || ask.fragment_byte().unwrap_or(0) != 0 {
                return Err("page interrupted a row");
            }
            ask.validate_page(&page)?;
            return Ok(QueryStep::Page(page));
        };
        if ask.fragment_byte() != Some(f.byte)
            || f.row != ask.offset
            || f.session != ask.session
            || f.row >= f.total_rows
            || ask.result.is_some_and(|r| r != f.result)
            || f.text.is_empty()
            || f.byte
                .checked_add(f.text.len() as u64)
                .is_none_or(|end| end > f.length)
            || serde_json::to_vec(&f.text).unwrap().len() + 1 > ask.page_bytes() as usize
        {
            return Err("unexpected or oversized query fragment");
        }
        if let Some(first) = &mut self.partial {
            if first.result != f.result
                || first.row != f.row
                || first.session != f.session
                || first.variables != f.variables
                || first.length != f.length
                || first.total_rows != f.total_rows
                || first.text.len() as u64 != f.byte
                || ask.result != Some(first.result)
            {
                return Err("query continuation changed or skipped bytes");
            }
            first.text.push_str(&f.text);
        } else if f.byte == 0 {
            self.partial = Some(f)
        } else {
            return Err("missing initial fragment");
        }
        let full = self.partial.as_ref().unwrap();
        let byte = full.text.len() as u64;
        if byte < full.length {
            return Ok(QueryStep::More(QueryRequest {
                result: Some(full.result),
                accept: Some(QueryTransfer::QueryV3 { byte }),
                ..ask.clone()
            }));
        }
        let full = self.partial.take().unwrap();
        let row: QueryRow = serde_json::from_str(&full.text).map_err(|_| "malformed query row")?;
        if row.len() != full.variables.len() || serde_json::to_string(&row).unwrap() != full.text {
            return Err("bad query row width or encoding");
        }
        Ok(QueryStep::Page(QueryResponse {
            session: full.session,
            variables: full.variables,
            rows: vec![row],
            offset: full.row,
            total_rows: full.total_rows,
            result: full.result,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn first() -> QueryRequest {
        let mut ask = QueryRequest::first(ProjectionSession("r".into()), "SELECT ?x ?y {}");
        ask.max_bytes = 67;
        ask
    }
    #[test]
    fn a_v2_reader_can_ignore_the_offer_and_a_v2_request_is_unchanged() {
        #[derive(Serialize, Deserialize, Debug, Eq, PartialEq)]
        enum OldRequest {
            QueryV2 {
                session: ProjectionSession,
                query: String,
                offset: u64,
                result: Option<ContentHash>,
                max_bytes: u32,
            },
        }
        let ask = first();
        let old = OldRequest::QueryV2 {
            session: ask.session.clone(),
            query: ask.query.clone(),
            offset: ask.offset,
            result: ask.result,
            max_bytes: ask.max_bytes,
        };
        let bytes = crate::wire::encode(&old).unwrap();
        let v2 = CarrierRequestBody::Query(ask.clone());
        assert_eq!(bytes, crate::wire::encode(&v2).unwrap());
        assert_eq!(
            crate::wire::decode::<CarrierRequestBody>(&bytes).unwrap(),
            v2
        );
        let offered = CarrierRequestBody::Query(ask.accepting_fragments());
        let bytes = crate::wire::encode(&offered).unwrap();
        assert_eq!(crate::wire::decode::<OldRequest>(&bytes).unwrap(), old);
    }

    #[test]
    fn changing_a_character_cannot_commit_a_fragmented_row() {
        let mut result =
            PreparedQueryResult::new(vec!["a".into()], vec![vec![Some("x".repeat(200))]]);
        let mut ask = first().accepting_fragments();
        let mut state = QueryAssembly::default();
        let mut altered = false;
        loop {
            let QueryDelivery::Fragment(mut f) = result.delivery(&ask).unwrap() else {
                panic!()
            };
            if f.byte > 0 && !altered {
                f.text = f.text.replacen('x', "z", 1);
                altered = true;
            }
            match state.receive(&ask, QueryDelivery::Fragment(f)).unwrap() {
                QueryStep::More(next) => ask = next,
                QueryStep::Page(page) => {
                    assert!(altered);
                    let (mut vars, mut rows, mut total) = (vec![], vec![], None);
                    assert!(page.append_to(&mut vars, &mut rows, &mut total).is_err());
                    assert!(vars.is_empty() && rows.is_empty() && total.is_none());
                    break;
                },
            }
        }
    }

    #[test]
    fn v2_stays_whole_and_only_v3_continues() {
        let rows = vec![
            vec![Some(format!("\"{}\"@fr", "aé🦆\\\"".repeat(200))), None],
            vec![None, Some("\"\"".into())],
        ];
        let mut result = PreparedQueryResult::new(vec!["x".into(), "y".into()], rows.clone());
        let mut ask = first();
        assert!(result.delivery(&ask).is_err());
        ask = ask.accepting_fragments();
        let mut state = QueryAssembly::default();
        let (mut names, mut out, mut total) = (vec![], vec![], None);
        loop {
            let delivery = result.delivery(&ask).unwrap();
            if let QueryDelivery::Fragment(f) = &delivery {
                assert!(serde_json::to_vec(&f.text).unwrap().len() < 67);
                assert!(
                    QueryAssembly::default()
                        .receive(&first(), QueryDelivery::Fragment(f.clone()))
                        .is_err()
                );
            }
            match state.receive(&ask, delivery).unwrap() {
                QueryStep::More(next) => {
                    assert!(out.is_empty());
                    ask = next
                },
                QueryStep::Page(page) => {
                    let next = ask.next(&page);
                    page.append_to(&mut names, &mut out, &mut total).unwrap();
                    if let Some(next) = next {
                        ask = next
                    } else {
                        break;
                    }
                },
            }
        }
        assert_eq!(rows, out);
    }
    #[test]
    fn a_replayed_or_changed_fragment_cannot_finish_a_row() {
        let mut result =
            PreparedQueryResult::new(vec!["a".into()], vec![vec![Some("x".repeat(900))]]);
        let ask = first().accepting_fragments();
        let mut state = QueryAssembly::default();
        let QueryStep::More(next) = state.receive(&ask, result.delivery(&ask).unwrap()).unwrap()
        else {
            panic!()
        };
        assert!(
            state
                .receive(&next, result.delivery(&ask).unwrap())
                .is_err()
        );
        let QueryDelivery::Fragment(mut changed) = result.delivery(&next).unwrap() else {
            panic!()
        };
        changed.variables.clear();
        assert!(
            state
                .receive(&next, QueryDelivery::Fragment(changed))
                .is_err()
        );
        let mut wrong = next;
        wrong.result = None;
        assert!(result.delivery(&wrong).is_err());
    }
}
