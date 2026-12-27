//! A page that Genet has parsed, lent to Mere, which finds the statements in it.

use std::borrow::Cow;
use std::collections::BTreeSet;

use layout_dom_api::{LayoutDom, NodeKind, QualName};
use mere::acquire::markup::{Content, Markup};

/// How many characters a [`Place`] shows of an element that is not a script.
const MAX_SHOWN: usize = 2_000;

pub struct PageTree<'a, D>(pub &'a D);

impl<D: LayoutDom> Markup for PageTree<'_, D> {
    type Node = D::NodeId;

    fn document(&self) -> D::NodeId {
        self.0.document()
    }

    fn children(&self, node: D::NodeId) -> impl Iterator<Item = D::NodeId> {
        self.0.dom_children(node)
    }

    fn content(&self, node: D::NodeId) -> Content<'_> {
        let text = || self.0.text(node).unwrap_or_default();
        match self.0.kind(node) {
            NodeKind::Text | NodeKind::CdataSection => Content::Text(text()),
            NodeKind::Comment => Content::Comment(text()),
            NodeKind::Element => {
                self.0
                    .element_name(node)
                    .map_or(Content::Other, |name| Content::Element {
                        namespace: &name.ns,
                        name: &name.local,
                    })
            },
            _ => Content::Other,
        }
    }

    fn attributes(&self, node: D::NodeId) -> impl Iterator<Item = (Cow<'_, str>, &str)> {
        self.0
            .attributes(node)
            .map(|attribute| (written(attribute.name), attribute.value))
    }
}

fn written(name: &QualName) -> Cow<'_, str> {
    match &name.prefix {
        Some(prefix) => Cow::Owned(format!("{prefix}:{}", name.local)),
        None => Cow::Borrowed(&name.local),
    }
}

/// What a page has where a statement was found, for a person who checks one against the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub order: u64,
    pub element_id: Option<String>,
    /// The text of a script. Of another element, its tag and its text, which may be cut short.
    pub text: String,
}

/// Finds places by the `order` of Mere's claims.
pub fn places<D: LayoutDom>(dom: &D, orders: &BTreeSet<u64>) -> Vec<Place> {
    let mut found = Vec::new();
    let mut pending = vec![dom.document()];
    for order in 0..=orders.last().copied().unwrap_or_default() {
        let Some(node) = pending.pop() else {
            break;
        };
        if orders.contains(&order) {
            found.extend(place(dom, node, order));
        }
        push_children(dom, node, &mut pending);
    }
    found
}

fn place<D: LayoutDom>(dom: &D, node: D::NodeId, order: u64) -> Option<Place> {
    let name = dom.element_name(node)?;
    let page = PageTree(dom);
    let element_id = page
        .attributes(node)
        .find_map(|(name, value)| (name == "id").then(|| value.to_owned()));
    let text = if &*name.local == "script" {
        text(dom, node, usize::MAX)
    } else {
        let mut tag = format!("<{}", written(name));
        for (name, value) in page.attributes(node) {
            let value = value.replace('&', "&amp;").replace('"', "&quot;");
            tag.push_str(&format!(" {name}=\"{value}\""));
        }
        tag.push('>');
        tag.push_str(&text(dom, node, MAX_SHOWN * char::MAX_LEN_UTF8));
        match tag.char_indices().nth(MAX_SHOWN) {
            Some((end, _)) => format!("{}…", &tag[..end]),
            None => tag,
        }
    };
    Some(Place {
        order,
        element_id,
        text,
    })
}

/// The text in an element, up to the piece that passes the limit in bytes.
fn text<D: LayoutDom>(dom: &D, node: D::NodeId, limit: usize) -> String {
    let mut text = String::new();
    let mut pending = vec![node];
    while let Some(node) = pending.pop()
        && text.len() <= limit
    {
        if let Content::Text(piece) = PageTree(dom).content(node) {
            text.push_str(piece);
        }
        push_children(dom, node, &mut pending);
    }
    text
}

fn push_children<D: LayoutDom>(dom: &D, node: D::NodeId, pending: &mut Vec<D::NodeId>) {
    let first = pending.len();
    pending.extend(dom.dom_children(node));
    pending[first..].reverse();
}

#[cfg(test)]
mod tests {
    use genet_static_dom::StaticDocument;
    use mere::ContextCache;
    use mere::acquire::markup::{ReadOptions, read};
    use mere::acquire::page_claims::Syntax;

    use super::*;

    const PAGE: &str = r##"<!doctype html><!-- a note -->
<html lang="en"><head><title>Ada</title><base href="/people/">
<script type="application/ld+json" id="data">{"@id": "ada", "https://schema.org/name": "Ada"}</script>
<template><p property="https://schema.org/name">nobody</p></template></head>
<body><p about="ada" property="https://schema.org/jobTitle" title="&quot;first&quot;">Program<b>mer</b></p>
<svg><a xlink:href="fr" xml:lang="fr" about="ada" property="https://schema.org/knowsLanguage"><text>français</text></a></svg>
<div itemscope itemid="ada" itemtype="https://schema.org/Person">
<a itemprop="knows" href="charles">Charles</a></div></body></html>"##;

    fn lines<D: LayoutDom>(dom: &D) -> (Vec<(Syntax, u64)>, Vec<String>) {
        let claims = read(
            &PageTree(dom),
            "https://e.org/index.html#top",
            &ContextCache::full(),
            &ReadOptions::default(),
        );
        assert_eq!(claims.diagnostics, []);
        let blocks = claims.blocks.iter();
        let mut lines: Vec<_> = blocks
            .clone()
            .flat_map(|block| &block.quads)
            .map(ToString::to_string)
            .collect();
        lines.sort();
        let places = blocks.map(|block| (block.syntax, block.order)).collect();
        (places, lines)
    }

    #[test]
    fn a_page_states_with_all_three_syntaxes() {
        let dom = StaticDocument::parse(PAGE);
        let (blocks, lines) = lines(&dom);
        assert_eq!(
            lines,
            [
                "<https://e.org/people/ada> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <https://schema.org/Person>",
                "<https://e.org/people/ada> <https://schema.org/jobTitle> \"Programmer\"@en",
                "<https://e.org/people/ada> <https://schema.org/knows> <https://e.org/people/charles>",
                "<https://e.org/people/ada> <https://schema.org/knowsLanguage> \"français\"@fr",
                "<https://e.org/people/ada> <https://schema.org/name> \"Ada\"",
            ]
        );
        let syntaxes: BTreeSet<_> = blocks.iter().map(|(syntax, _)| *syntax).collect();
        assert_eq!(syntaxes.len(), 3);
    }

    #[test]
    fn a_script_and_an_element_are_found_by_their_place() {
        let dom = StaticDocument::parse(PAGE);
        let scripts = gather::extract_json_ld_blocks(&dom);
        let (blocks, _) = lines(&dom);
        let of = |wanted| {
            let blocks = blocks.iter().filter(|(syntax, _)| *syntax == wanted);
            places(&dom, &blocks.map(|(_, order)| *order).collect())
        };
        let [script] = of(Syntax::JsonLd).try_into().unwrap();
        assert_eq!(script.order, scripts[0].document_order);
        assert_eq!(script.text, scripts[0].dom_text);
        assert_eq!(script.element_id.as_deref(), Some("data"));
        let texts: Vec<_> = of(Syntax::Rdfa)
            .into_iter()
            .map(|place| place.text)
            .collect();
        assert_eq!(
            texts,
            [
                r#"<p about="ada" property="https://schema.org/jobTitle" title="&quot;first&quot;">Programmer"#,
                r#"<a xlink:href="fr" xml:lang="fr" about="ada" property="https://schema.org/knowsLanguage">français"#,
            ]
        );
        assert_eq!(places(&dom, &BTreeSet::new()), []);
        assert_eq!(places(&dom, &BTreeSet::from([0, 1_000_000])), []);
    }

    #[test]
    fn a_long_element_is_cut_short() {
        let text = "é".repeat(3 * MAX_SHOWN);
        let dom = StaticDocument::parse(&format!("<p property='dc:title'>{text}</p>"));
        let (blocks, _) = lines(&dom);
        let [place] = places(&dom, &BTreeSet::from([blocks[0].1]))
            .try_into()
            .unwrap();
        assert_eq!(place.text.chars().count(), MAX_SHOWN + 1);
        assert!(place.text.ends_with("éé…"));
    }
}
