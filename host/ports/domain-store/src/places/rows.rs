use super::*;
impl Panel {
    pub(super) fn render(&mut self) {
        let m = &mut self.model;
        m.other_domains = !m.temporary && m.together.is_empty() && self.linking.is_none();
        m.rows.clear();
        m.coverage.clear();
        m.current = None;
        m.can_edit = false;
        m.prev = false;
        m.next = false;
        m.linking = self.linking.as_ref().map(|l| l.2.clone());
        let Some(reading) = self.state.as_ref().and_then(|s| s.reading.as_ref()) else {
            return;
        };
        if reading.incomplete {
            m.coverage
                .push("Some items are restricted or unavailable.".into());
        }
        for owner in &reading.owners {
            let mode = match owner.history {
                History::Local => "this device",
                History::Personal => "personal mesh",
                History::Unavailable => "unavailable",
            };
            m.coverage.push(format!("{} · {mode}", owner.domain));
            if let Some(detail) = &owner.detail {
                m.coverage.push(detail.clone());
            }
        }
        let label = |i: usize| format!("{} · {}", reading.facts[i].label, reading.facts[i].domain);
        if let Some(i) = reading
            .facts
            .iter()
            .position(|f| Some(f.reference) == self.selected)
        {
            m.current = Some(label(i));
            let local = reading
                .owners
                .iter()
                .any(|owner| owner.domain == reading.facts[i].domain);
            m.can_edit = m.together.is_empty()
                && !m.temporary
                && self
                    .linking
                    .as_ref()
                    .map_or(local, |s| s.0 != reading.facts[i].reference);
        } else {
            m.expanded = true;
        }
        let mut rows = Vec::new();
        if m.expanded {
            let needle = m.search.text().to_lowercase();
            for i in 0..reading.facts.len() {
                let title = label(i);
                if title.to_lowercase().contains(&needle) {
                    rows.push(Row {
                        label: title,
                        related: Some(i),
                        withdraw: None,
                    });
                }
            }
        } else if let Some(selected) = self.selected {
            for (i, edge) in reading.edges.iter().enumerate() {
                match edge {
                    Edge::Restricted { source } if *source == selected => rows.push(Row {
                        label: "Restricted target".into(),
                        ..Default::default()
                    }),
                    Edge::Visible(a) if a.source == selected || a.target == selected => {
                        let outgoing = a.source == selected;
                        let other = if outgoing { a.target } else { a.source };
                        if let Some(j) = reading.facts.iter().position(|f| f.reference == other) {
                            rows.push(Row {
                                label: format!("{} {}", if outgoing { "→" } else { "←" }, label(j)),
                                related: Some(j),
                                withdraw: (outgoing && m.together.is_empty() && !m.temporary)
                                    .then_some(i),
                            });
                        }
                    },
                    _ => {},
                }
            }
        }
        if rows.is_empty() {
            rows.push(Row {
                label: if m.expanded {
                    "No matching items."
                } else {
                    "No visible links."
                }
                .into(),
                ..Default::default()
            });
        }
        self.skip = self.skip.min((rows.len().saturating_sub(1) / PAGE) * PAGE);
        m.prev = self.skip > 0;
        m.next = rows.len() > self.skip + PAGE;
        m.rows = rows.into_iter().skip(self.skip).take(PAGE).collect();
    }
}
