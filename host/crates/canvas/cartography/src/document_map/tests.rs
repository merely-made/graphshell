use super::*;
fn views() -> (DocumentMap, DocumentMap) {
    let mut r = Reading::new(Edition::new("reader", "work", "1", "book/1"));
    r.push(None, Part::new("root", "book", "The book"));
    r.push(
        Some("root"),
        Part::new("fig", "image", "Image").role("figure"),
    );
    r.connect("root", "fig", "includes");
    r.connect("fig", "root", "includes");
    let doc = Arc::new(r);
    let mut a = DocumentMap::new(doc.clone(), 1).unwrap();
    let mut b = DocumentMap::new(doc, 2).unwrap();
    b.arrangement.mixed = true;
    for m in [&mut a, &mut b] {
        let area = BoardRect::new(10., 10., 240., 300.);
        m.project(area);
        let root = m.offer(&m.rows[0]);
        assert!(m.toggle(&root));
        m.project(area);
        assert_eq!(m.rows.len(), 3);
    }
    (a, b)
}
#[test]
fn pulls_clip_but_moves_do_not() {
    let (mut a, mut b) = views();
    let first = a.offer(&a.rows[1]);
    let second = a.offer(&a.rows[2]);
    let other = b.offer(&b.rows[2]);
    assert_eq!(a.target(&first, false), a.target(&second, false));
    assert_ne!(a.target(&first, true), a.target(&second, true));
    assert_eq!(a.target(&second, true), b.target(&other, true));
    assert_eq!(a.release(&second, 600., 500., false), DropResult::Cancel);
    assert!(matches!(
        a.release(&second, 600., 500., true),
        DropResult::Clip(_)
    ));
    assert_eq!(b.release(&other, 600., 500., true), DropResult::Move);
    assert!(!b.current(&other));
    b.project(b.bounds);
    assert_eq!(b.hit(601., 501.).unwrap().target, second.target);
}
#[test]
fn cycles_are_local_and_stale_offers_refused() {
    let (mut a, _) = views();
    let first = a.offer(&a.rows[1]);
    assert!(a.toggle(&first));
    a.project(a.bounds);
    assert!(a.rows[2].recursive);
    assert!(!a.toggle(&a.offer(&a.rows[2])));
    assert!(!a.rows[3].recursive);
    a.filter("figure".into());
    assert!(!a.current(&first));
    a.project(a.bounds);
    assert_eq!(a.rows.len(), 1);
    assert_eq!(a.rows[0].target, first.target);
}

#[test]
fn marks_context_and_replaced_occurrences_preserve_targets_not_authority() {
    let (mut map, second) = views();
    let offer = map.offer(&map.rows[1]);
    assert!(!second.current(&offer));
    for mark in [Mark::Favicon, Mark::Emblem, Mark::Card, Mark::Context] {
        map.arrangement.mark = mark;
        map.project(map.bounds);
        let r = map.rows[1].rect;
        assert_eq!(map.hit(r.x + 1., r.y + 1.).unwrap(), offer);
    }
    for i in [1, 2] {
        let at = map.offer(&map.rows[i]);
        assert!(map.open_context(&at));
        let rect = map.context_rect(i - 1);
        assert_eq!(map.hit(rect.x + 1., rect.y + 1.).unwrap().place, at.place);
        assert!(!map.current(&at));
    }
    assert_eq!(map.context_cards().count(), 2);
}

#[test]
fn wide_deep_and_repeated_windows_resume_without_building_a_map_per_part() {
    use std::time::Instant;
    for n in [10_000usize, 100_000] {
        for family in ["deep", "wide", "repeated"] {
            let mut reading = Reading::new(Edition::new("reader", "large", "1", "records"));
            reading.push(None, Part::new("0", "collection", "Root"));
            for i in 1..n {
                let parent = if family == "deep" {
                    (i - 1).to_string()
                } else {
                    "0".to_string()
                };
                reading.push(
                    Some(&parent),
                    Part::new(i.to_string(), "cell", format!("row {i}")),
                );
                if family == "repeated" && i > 1 {
                    reading.connect("0", "1", "includes")
                }
            }
            let t = Instant::now();
            let mut map = DocumentMap::new(Arc::new(reading), 1).unwrap();
            assert!(map.rows.is_empty());
            let start = t.elapsed();
            let mut place = Placement {
                root: "0".into(),
                path: vec![],
            };
            map.arrangement.expanded.insert(place.clone());
            if family == "deep" {
                for e in map.reading.edges.iter().take(map.depth_limit - 1) {
                    place.path.push(e.id.clone());
                    map.arrangement.expanded.insert(place.clone());
                }
            }
            for size in [6, 32, 64] {
                map.page_size = size;
                map.offset = 0;
                let b = BoardRect::new(0., 0., 333., 2100.);
                map.project(b);
                let original = map.rows[0].target.clone();
                map.page(true);
                map.project(b);
                map.page(false);
                map.project(b);
                assert_eq!(map.rows[0].target, original);
                assert!(map.rows.len() <= size);
                if family != "deep" {
                    let last = map.reading.edges.last().unwrap().id.clone();
                    assert!(map.seek(&Placement {
                        root: "0".into(),
                        path: vec![last]
                    }));
                    let id = map.rows[0].place.clone();
                    map.project(b);
                    assert_eq!(map.rows[0].place, id);
                    // Seek ends at a one-row tail. Measure a full window
                    // rather than reporting that tail for every window size.
                    map.offset = 0;
                    map.project(b);
                }
                assert_eq!(map.rows.len(), size);
                let t = Instant::now();
                for _ in 0..20 {
                    map.project(b);
                }
                let frame = t.elapsed() / 20;
                let t = Instant::now();
                let o = map.offer(&map.rows[0]);
                assert!(map.select(&o, false, false));
                let pick = t.elapsed();
                assert!(map.walk.checkpoints.len() <= 256);
                eprintln!(
                    "{family}: parts={n}, window={size}, cold={start:?}, warm={frame:?}, input={pick:?}, retained=0, served=0"
                );
                assert!(!map.selected.is_empty());
                if n == 10_000 && !cfg!(debug_assertions) {
                    assert!(frame.as_millis() < 8 && pick.as_millis() < 16);
                }
            }
        }
    }
}
