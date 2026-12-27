#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrailRemoved {
    pub node_id: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrailInput {
    pub recent_urls: Vec<String>,
    pub history_urls: Vec<String>,
    pub removed: Vec<TrailRemoved>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrailItem {
    SectionTitle(&'static str),
    Row(String),
    MutedRow(&'static str),
    Recover { text: String, node_id: String },
}

pub fn short_url(url: &str) -> String {
    url.strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url)
        .chars()
        .take(56)
        .collect()
}

pub fn build_trail_items(input: &TrailInput) -> Vec<TrailItem> {
    let mut items = vec![TrailItem::SectionTitle("Recent")];
    if input.recent_urls.is_empty() {
        items.push(TrailItem::MutedRow("nothing visited yet"));
    } else {
        for url in &input.recent_urls {
            items.push(TrailItem::Row(short_url(url)));
        }
    }

    if input.history_urls.len() > 1 {
        items.push(TrailItem::SectionTitle("This node"));
        for url in &input.history_urls {
            items.push(TrailItem::Row(short_url(url)));
        }
    }

    if !input.removed.is_empty() {
        items.push(TrailItem::SectionTitle("Removed"));
        for tomb in &input.removed {
            items.push(TrailItem::Recover {
                text: short_url(&tomb.url),
                node_id: tomb.node_id.clone(),
            });
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_projects_the_recent_hint_only() {
        let items = build_trail_items(&TrailInput::default());
        assert_eq!(
            items,
            vec![
                TrailItem::SectionTitle("Recent"),
                TrailItem::MutedRow("nothing visited yet"),
            ]
        );
    }

    #[test]
    fn sections_appear_only_when_populated() {
        let items = build_trail_items(&TrailInput {
            recent_urls: vec!["https://example.com/a".into()],
            history_urls: vec!["https://example.com/a".into()],
            removed: Vec::new(),
        });
        assert!(items.contains(&TrailItem::SectionTitle("Recent")));
        assert!(!items.contains(&TrailItem::SectionTitle("This node")));
        assert!(!items.contains(&TrailItem::SectionTitle("Removed")));
    }

    #[test]
    fn removed_rows_carry_the_recovery_node_id() {
        let items = build_trail_items(&TrailInput {
            recent_urls: vec!["https://example.com/a".into()],
            history_urls: vec![
                "https://example.com/a".into(),
                "https://example.com/b".into(),
            ],
            removed: vec![TrailRemoved {
                node_id: "123".into(),
                url: "https://example.com/z".into(),
            }],
        });
        assert!(items.contains(&TrailItem::SectionTitle("This node")));
        assert!(items.iter().any(|item| matches!(
            item,
            TrailItem::Recover { node_id, text } if node_id == "123" && text == "example.com/z"
        )));
    }

    #[test]
    fn short_url_strips_web_schemes_and_caps_length() {
        assert_eq!(short_url("https://example.com/x"), "example.com/x");
        assert_eq!(short_url("gemini://long.example"), "gemini://long.example");
        assert_eq!(short_url(&format!("https://{}", "a".repeat(99))).len(), 56);
    }
}
