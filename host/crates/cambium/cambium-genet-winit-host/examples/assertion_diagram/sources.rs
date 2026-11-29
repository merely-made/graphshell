// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! The original two source identities, with small local documents for this example.
//! Record offsets are UTF-8 byte ranges in a specific revision of one document.

pub struct Source {
    pub id: &'static str,
    pub title: &'static str,
    pub short_title: &'static str,
    pub diagram_label: &'static str,
    pub revision: &'static str,
    pub body: &'static str,
}

pub static SOURCES: [Source; 2] = [
    Source {
        id: "A",
        title: "An editorial history of the changes made to this unusually long document title",
        short_title: "Editorial history",
        diagram_label: "An editorial history of the\nchanges made to this\nunusually long document\ntitle",
        revision: "editorial-v1",
        body: "An editor’s note quotes the proof: “Keep the earlier title in the index.” The note survives in the revised copy.",
    },
    Source {
        id: "B",
        title: "Source",
        short_title: "Source",
        diagram_label: "Source",
        revision: "proof-v1",
        body: "The first proof arrived on Tuesday. Keep the earlier title in the index. The second proof corrected the page numbers. Both copies were filed.",
    },
];

#[derive(Clone, Copy)]
pub struct Record {
    pub id: &'static str,
    pub label: &'static str,
    pub source: &'static str,
    pub revision: &'static str,
    pub start: usize,
    pub end: usize,
    pub exact: &'static str,
}

pub const RECORDS: [Record; 3] = [
    Record {
        id: "editor-note",
        label: "Quotation in the editorial note",
        source: "A",
        revision: "editorial-v1",
        start: 40,
        end: 76,
        exact: "Keep the earlier title in the index.",
    },
    Record {
        id: "source-proof",
        label: "Instruction in the first proof",
        source: "B",
        revision: "proof-v1",
        start: 36,
        end: 72,
        exact: "Keep the earlier title in the index.",
    },
    Record {
        id: "source-index",
        label: "Correction in the second proof",
        source: "B",
        revision: "proof-v1",
        start: 73,
        end: 117,
        exact: "The second proof corrected the page numbers.",
    },
];

pub struct Assertion {
    pub id: &'static str,
    pub label: &'static str,
    pub target: &'static str,
    pub quoted_record: Option<&'static str>,
}

// These handles come from the original flowchart replay. Only the quote has
// a recorded destination passage. A citation addresses the document as a whole.
pub const ASSERTIONS: [Assertion; 2] = [
    Assertion {
        id: "01a22528dd21-dc40ff8eb71b9d64-0000000000000001",
        label: "cites",
        target: "B",
        quoted_record: None,
    },
    Assertion {
        id: "01a22528dd2c-dc40ff8eb71b9d64-0000000000000002",
        label: "quotes",
        target: "B",
        quoted_record: Some("source-proof"),
    },
];

pub fn source(id: &str) -> Option<&'static Source> {
    SOURCES.iter().find(|source| source.id == id)
}

pub fn record(id: &str) -> Option<&'static Record> {
    RECORDS.iter().find(|record| record.id == id)
}

pub fn resolve(record: &Record) -> Option<(&'static str, &'static str, &'static str)> {
    let source = source(record.source)?;
    let selected = source.body.get(record.start..record.end)?;
    if source.revision != record.revision || selected.is_empty() || selected != record.exact {
        return None;
    }
    Some((
        &source.body[..record.start],
        selected,
        &source.body[record.end..],
    ))
}

pub fn quote_record(assertion: &Assertion) -> Option<&'static Record> {
    let record = record(assertion.quoted_record?)?;
    (record.source == assertion.target).then_some(record)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_text_resolves_in_the_asserted_target_and_revision() {
        let quoted = quote_record(&ASSERTIONS[1]).unwrap();
        assert_eq!(quoted.source, "B");
        assert_eq!(quoted.exact, RECORDS[0].exact);
        assert!(resolve(quoted).unwrap().0.ends_with("Tuesday. "));
        assert!(quote_record(&ASSERTIONS[0]).is_none());
        assert!(
            quote_record(&Assertion {
                target: "A",
                ..ASSERTIONS[1]
            })
            .is_none()
        );
        assert!(
            resolve(&Record {
                revision: "proof-v2",
                ..*quoted
            })
            .is_none()
        );
        assert!(
            resolve(&Record {
                end: quoted.end - 1,
                ..*quoted
            })
            .is_none()
        );
        assert!(
            resolve(&Record {
                start: 10,
                ..RECORDS[0]
            })
            .is_none()
        );
    }
}
