use super::*;

fn doc() -> Reading {
    let mut r = Reading::new(Edition::new("owner", "chapter", "first", "book/1"));
    r.push(None, Part::new("chapter", "chapter", "Intro"));
    let mut p = Part::new("a", "drawing", "First").role("figure");
    p.native_id = Some("durable".into());
    p.text = Some("one 📕 two".into());
    r.push(Some("chapter"), p);
    r.connect("chapter", "a", "includes");
    r.connect("a", "chapter", "includes");
    r.push(Some("chapter"), Part::new("b", "paragraph", "SECRET"));
    r
}
#[test]
fn use_is_not_a_placement() {
    let d = doc();
    let i = Index::new(&d).unwrap();
    let mut target = Target::part(&d.edition, "a");
    let original = target.selection().unwrap();
    target.inclusion.push("e0".into());
    assert!(i.contains(&target));
    assert_ne!(target.selection().unwrap(), original);
    target.inclusion = vec!["e1".into()];
    assert!(i.contains(&target));
    target.inclusion = vec!["e3".into()];
    assert!(!i.contains(&target));
    target.inclusion = vec!["e0".into(), "e1".into()];
    assert!(!i.contains(&target));
}
#[test]
fn ranges_use_exact_units_and_reject_split_surrogates() {
    let d = doc();
    let mut target = Target::part(&d.edition, "a");
    for (unit, end) in [("utf8", 8), ("utf16", 6), ("scalar", 5)] {
        target.selectors = vec![Selector::Text {
            unit: unit.into(),
            start: 4,
            end,
            quote: "📕".into(),
            prefix: String::new(),
            suffix: String::new(),
        }];
        assert!(d.contains(&target));
        let bytes = serde_json::to_vec(&target).unwrap();
        assert_eq!(serde_json::from_slice::<Target>(&bytes).unwrap(), target);
        if let Selector::Text { end, .. } = &mut target.selectors[0] {
            *end -= 1
        }
        assert!(!d.contains(&target));
    }
}
#[test]
fn bindings_do_not_rewrite_quoted_source() {
    let d = doc();
    let mut bound = Bound {
        exact: Target::part(&d.edition, "a"),
        binding: Binding::Fixed,
        native_id: Some("durable".into()),
        quote: None,
    };
    let mut next = d.clone();
    next.edition.revision = "second".into();
    let i = Index::new(&next).unwrap();
    assert_eq!(bound.resolve(Ok(Some(&i))), Resolution::Unavailable);
    bound.binding = Binding::Following;
    assert_eq!(
        bound.resolve(Ok(Some(&i))),
        Resolution::Exact(Target::part(&next.edition, "a"))
    );
    bound.exact.inclusion.push("e0".into());
    next.edges.remove(0);
    assert_eq!(
        bound.resolve(Ok(Some(&Index::new(&next).unwrap()))),
        Resolution::Missing
    );
    assert_eq!(bound.exact.edition, d.edition);
    bound.native_id = None;
    bound.quote = Some("one".into());
    next.parts[1].text = Some("one ... one".into());
    assert_eq!(
        bound.resolve(Ok(Some(&Index::new(&next).unwrap()))),
        Resolution::Ambiguous
    );
}
#[test]
fn traversal_scans_unpainted_structure_and_refuses_stale_queries() {
    let d = doc();
    let index = Index::new(&d).unwrap();
    let q = Query {
        all: true,
        role: Some("figure".into()),
        ..Default::default()
    };
    let first = index.page(&q, None, 1, 1).unwrap();
    assert!(first.items.is_empty());
    let next = first.next.as_ref().unwrap();
    assert!(index.page(&q, Some(next), 2, 1).is_err());
    assert!(index.page(&Query::default(), Some(next), 1, 1).is_err());
    assert_eq!(index.page(&q, Some(next), 1, 1).unwrap().items[0].0.id, "a");
    let children = Query {
        parent: Some("chapter".into()),
        ..Default::default()
    };
    assert_eq!(index.page(&children, None, 0, 20).unwrap().items.len(), 3);
}
#[test]
fn outward_scope_is_closed_and_omits_private_sibling() {
    let mut d = doc();
    let public = Edition::new("author", "selection", "1", "public");
    let approved = BTreeMap::from([("a".into(), "fig".into())]);
    let shared = d.scope(&approved, public.clone()).unwrap();
    let wire = serde_json::to_string(&shared).unwrap();
    assert_eq!(shared.parts[0].text, d.parts[1].text);
    for hidden in ["SECRET", "chapter", "durable", "First"] {
        assert!(!wire.contains(hidden));
    }
    d.parts[1].assets.push("b".into());
    assert!(d.scope(&approved, public).is_err());
    d.edges[0].from = "absent".into();
    assert!(d.validate().is_err());
}
#[test]
fn bounded_page_on_wide_table() {
    for count in [10_000, 100_000] {
        let mut r = Reading::new(Edition::new("owner", "book", "1", "sheet"));
        r.push(None, Part::new("sheet", "sheet", "Book"));
        for n in 0..count {
            r.push(Some("sheet"), Part::new(n.to_string(), "cell", "Value"));
        }
        let index = Index::new(&r).unwrap();
        let page = index
            .page(
                &Query {
                    parent: Some("sheet".into()),
                    ..Default::default()
                },
                None,
                1,
                32,
            )
            .unwrap();
        assert_eq!(
            (page.available, page.scanned, page.items.len()),
            (count, 32, 32)
        );
    }
}
