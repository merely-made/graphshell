use sceno::SourceRef;
use serde::{Deserialize, Serialize};

use crate::frozen::escape;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrozenTableRow {
    pub source: SourceRef,
    pub cells: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrozenTable {
    pub caption: String,
    pub columns: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sorted: Option<(usize, bool)>,
    pub rows: Vec<FrozenTableRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<FrozenTableGroup>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrozenTableGroup {
    pub position: usize,
    pub level: usize,
    pub label: String,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrozenTableError {
    Unlabelled,
    BlankColumn { column: usize },
    Ragged { row: usize, cells: usize },
    BlankCell { row: usize, column: usize },
    BadGroup { group: usize },
}

impl FrozenTable {
    pub fn check(&self) -> Result<(), FrozenTableError> {
        if self.caption.trim().is_empty() {
            return Err(FrozenTableError::Unlabelled);
        }
        if self.columns.is_empty() {
            return Err(FrozenTableError::BlankColumn { column: 0 });
        }
        if let Some(column) = self.columns.iter().position(|name| name.trim().is_empty()) {
            return Err(FrozenTableError::BlankColumn { column });
        }
        for (row, cells) in self.rows.iter().map(|row| &row.cells).enumerate() {
            if cells.len() != self.columns.len() {
                return Err(FrozenTableError::Ragged {
                    row,
                    cells: cells.len(),
                });
            }
            if let Some(column) = cells.iter().position(|cell| cell.trim().is_empty()) {
                return Err(FrozenTableError::BlankCell { row, column });
            }
        }
        if let Some(group) = self
            .groups
            .iter()
            .position(|g| g.label.trim().is_empty() || g.position >= self.rows.len())
        {
            return Err(FrozenTableError::BadGroup { group });
        }
        Ok(())
    }

    pub fn to_html(&self, id_prefix: &str) -> String {
        let mut html = format!(
            "<table class=\"frozen-table\"><caption id=\"{}-caption\">{}</caption><thead><tr>",
            escape(id_prefix),
            escape(&self.caption)
        );
        for (index, name) in self.columns.iter().enumerate() {
            let sort = match self.sorted {
                Some((column, true)) if column == index => " aria-sort=\"descending\"",
                Some((column, false)) if column == index => " aria-sort=\"ascending\"",
                _ => "",
            };
            html.push_str(&format!("<th scope=\"col\"{sort}>{}</th>", escape(name)));
        }
        html.push_str("</tr></thead>");
        if self.groups.is_empty() {
            html.push_str("<tbody>");
        }
        let mut open: Vec<String> = Vec::new();
        let mut next_group = 0;
        for (at, row) in self.rows.iter().enumerate() {
            let mut started = false;
            while let Some(group) = self.groups.get(next_group).filter(|g| g.position == at) {
                if !started {
                    if at > 0 {
                        html.push_str("</tbody>");
                    }
                    html.push_str("<tbody>");
                    started = true;
                }
                open.truncate(group.level);
                let id = format!("{}-group-{next_group}", escape(id_prefix));
                let headers = if open.is_empty() {
                    String::new()
                } else {
                    format!(" headers=\"{}\"", open.join(" "))
                };
                let rows = if group.count == 1 { "row" } else { "rows" };
                html.push_str(&format!(
                    "<tr class=\"frozen-group\" data-level=\"{}\"><th scope=\"rowgroup\" colspan=\"{}\" id=\"{id}\"{headers}>{}, {} {rows}</th></tr>",
                    group.level,
                    self.columns.len(),
                    escape(&group.label),
                    group.count,
                ));
                open.push(id);
                next_group += 1;
            }
            html.push_str(&format!(
                "<tr data-source-adapter=\"{}\" data-source-id=\"{}\">",
                escape(&row.source.adapter),
                escape(&row.source.id)
            ));
            for (index, cell) in row.cells.iter().enumerate() {
                if index == 0 {
                    html.push_str(&format!("<th scope=\"row\">{}</th>", escape(cell)));
                } else {
                    html.push_str(&format!("<td>{}</td>", escape(cell)));
                }
            }
            html.push_str("</tr>");
        }
        if !self.groups.is_empty() && self.rows.is_empty() {
            html.push_str("<tbody>");
        }
        html.push_str("</tbody></table>");
        html
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> FrozenTable {
        FrozenTable {
            caption: "Reading list".into(),
            columns: vec!["Title".into(), "Pages".into()],
            sorted: Some((1, true)),
            rows: vec![FrozenTableRow {
                source: SourceRef::new("books", "b<1>"),
                cells: vec!["Dune & more".into(), "412".into()],
            }],
            groups: Vec::new(),
        }
    }

    #[test]
    fn each_innermost_group_is_a_body_led_by_its_headings() {
        let row = |title: &str| FrozenTableRow {
            source: SourceRef::new("books", title),
            cells: vec![title.into(), "1".into()],
        };
        let group = |position, level, label: &str, count| FrozenTableGroup {
            position,
            level,
            label: label.into(),
            count,
        };
        let grouped = FrozenTable {
            rows: vec![row("a"), row("b"), row("c")],
            groups: vec![
                group(0, 0, "Shelf: art", 2),
                group(0, 1, "Year: 1", 1),
                group(1, 1, "Year: 2", 1),
                group(2, 0, "Shelf: sea", 1),
                group(2, 1, "Year: 2", 1),
            ],
            ..table()
        };
        assert_eq!(grouped.check(), Ok(()));
        let html = grouped.to_html("t");
        assert_eq!(html.matches("<tbody>").count(), 3);
        assert_eq!(html.matches("scope=\"rowgroup\"").count(), 5);
        assert!(html.contains(
            "<th scope=\"rowgroup\" colspan=\"2\" id=\"t-group-0\">Shelf: art, 2 rows</th>"
        ));
        assert!(html.contains(
            "<tbody><tr class=\"frozen-group\" data-level=\"1\"><th scope=\"rowgroup\" colspan=\"2\" id=\"t-group-2\" headers=\"t-group-0\">Year: 2, 1 row</th></tr>"
        ));
        assert!(html.contains("id=\"t-group-4\" headers=\"t-group-3\""));
        let mut bad = grouped.clone();
        bad.groups[1].label = " ".into();
        assert_eq!(bad.check(), Err(FrozenTableError::BadGroup { group: 1 }));
    }

    #[test]
    fn a_frozen_table_has_a_caption_and_one_column_header_per_field() {
        let html = table().to_html("t");
        assert!(html.contains("<caption id=\"t-caption\">Reading list</caption>"));
        assert_eq!(html.matches("scope=\"col\"").count(), 2);
        assert!(html.contains("<th scope=\"col\" aria-sort=\"descending\">Pages</th>"));
        assert!(html.contains("<th scope=\"row\">Dune &amp; more</th><td>412</td>"));
        assert!(html.contains("data-source-id=\"b&lt;1&gt;\""));
        assert_eq!(table().check(), Ok(()));
    }

    #[test]
    fn a_blank_or_ragged_table_is_refused() {
        let mut blank = table();
        blank.caption = " ".into();
        assert_eq!(blank.check(), Err(FrozenTableError::Unlabelled));
        let mut ragged = table();
        ragged.rows[0].cells.pop();
        assert_eq!(
            ragged.check(),
            Err(FrozenTableError::Ragged { row: 0, cells: 1 })
        );
        let mut empty = table();
        empty.rows[0].cells[1] = String::new();
        assert_eq!(
            empty.check(),
            Err(FrozenTableError::BlankCell { row: 0, column: 1 })
        );
    }
}
