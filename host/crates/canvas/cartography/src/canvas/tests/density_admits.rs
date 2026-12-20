use super::density::{dealt, generated, until_settled};
use crate::canvas::physics_catalog::{LawSources, PhysicsLaw, PhysicsOverlay};
use crate::canvas::tests::ThroughView;
use kernel::graph::Graph;

#[derive(Clone, Copy)]
enum Joining {
    AsBuilt,
    Alone,
    Overlay(PhysicsOverlay),
    Bonds,
}

impl Joining {
    fn name(self) -> String {
        match self {
            Joining::AsBuilt => "density alone, as the catalog runs it".into(),
            Joining::Alone => "density alone, converting".into(),
            Joining::Overlay(o) => format!("+ {}", o.label()),
            Joining::Bonds => "+ bonds (edge springs)".into(),
        }
    }
}

fn one_start(graph: &Graph, k: u64, joining: Joining) -> (f32, f32, usize, u32) {
    let mut canvas = dealt(graph, k);
    canvas.pick_law(PhysicsLaw::Density).unwrap();
    let forces = {
        let inputs = canvas.law_inputs();
        let mut law = crate::canvas::physics_catalog::density_law(
            inputs.masses(crate::canvas::physics_catalog::PhysicsMassSource::Degree),
        );
        law.converts = !matches!(joining, Joining::AsBuilt);
        let mut forces: Vec<Box<dyn seiche::Force>> = vec![Box::new(law)];
        match joining {
            Joining::AsBuilt | Joining::Alone => {},
            Joining::Overlay(o) => forces.push(inputs.overlay_force(o, LawSources::bare())),
            Joining::Bonds => forces.push(Box::new(seiche::EdgeSpring::default())),
        }
        forces
    };
    canvas.physics.set_forces(forces);
    let ticks = until_settled(&mut canvas, 60 * 122);
    let stats = canvas.layout_stats();
    (
        stats.mass_area_rank,
        stats.density_cv,
        stats.overlaps,
        ticks,
    )
}

fn print_rows(name: &str, joining: Joining, rows: &[(f32, f32, usize, u32)]) {
    let mean = rows.iter().map(|r| r.0).sum::<f32>() / rows.len() as f32;
    let lowest = rows.iter().map(|r| r.0).fold(f32::INFINITY, f32::min);
    let at_eight = rows.iter().filter(|r| r.0 >= 0.8).count();
    println!(
        "{name} {}: rank mean {mean:.3}, lowest {lowest:.3}, {at_eight} of {} at 0.8 or more; \
         per start {}",
        joining.name(),
        rows.len(),
        rows.iter()
            .map(|(r, cv, o, t)| format!("{r:.3} (cv {cv:.3}, {o} overlaps, {t} ticks)"))
            .collect::<Vec<_>>()
            .join(", ")
    );
}

#[test]
#[ignore = "release probe for G3's Density question; prints its table"]
fn probe_density_with_each_overlay_converted() {
    let mut candidates = vec![Joining::AsBuilt, Joining::Alone, Joining::Bonds];
    candidates.extend(PhysicsOverlay::ALL.map(Joining::Overlay));
    for (name, graph) in [("gen-50", generated(50, 3)), ("gen-200", generated(200, 7))] {
        for joining in &candidates {
            let rows: Vec<_> = (0..4).map(|k| one_start(&graph, k, *joining)).collect();
            print_rows(name, *joining, &rows);
        }
    }
}

#[test]
#[ignore = "release probe for F73; prints its table"]
fn probe_f73_candidates_over_all_sixteen_starts() {
    let candidates = [
        PhysicsOverlay::DegreeRepulsion,
        PhysicsOverlay::GravityLocus,
        PhysicsOverlay::Tide,
    ];
    for (name, graph) in [("gen-50", generated(50, 3)), ("gen-200", generated(200, 7))] {
        for overlay in candidates {
            let rows: Vec<_> = (0..16)
                .map(|k| one_start(&graph, k, Joining::Overlay(overlay)))
                .collect();
            print_rows(name, Joining::Overlay(overlay), &rows);
            let holds = rows.iter().all(|r| r.0 >= 0.7);
            println!(
                "{name} {}: {}",
                overlay.label(),
                if holds {
                    "holds the bar"
                } else {
                    "misses the bar"
                }
            );
        }
    }
}

const RESOLUTION: f32 = 0.001;

fn holds_the_bar(rank: f32) -> bool {
    (rank / RESOLUTION).round() * RESOLUTION >= 0.7 - RESOLUTION - f32::EPSILON
}

#[test]
fn the_bar_holds_to_the_run_s_resolution() {
    assert!(holds_the_bar(0.7) && holds_the_bar(0.6991) && holds_the_bar(0.6986));
    assert!(!holds_the_bar(0.6984) && !holds_the_bar(0.698));
}

#[test]
#[ignore = "release receipt: the module doc's one line runs it"]
fn every_overlay_density_admits_holds_its_bar_at_all_sixteen_starts() {
    for (name, graph) in [("gen-50", generated(50, 3)), ("gen-200", generated(200, 7))] {
        for &overlay in crate::canvas::physics_catalog::DENSITY_ADMITS {
            let rows: Vec<_> = (0..16)
                .map(|k| {
                    let mut canvas = dealt(&graph, k);
                    canvas.pick_law(PhysicsLaw::Density).unwrap();
                    canvas.pick_overlays(vec![overlay]).unwrap();
                    let ticks = until_settled(&mut canvas, 60 * 122);
                    let stats = canvas.layout_stats();
                    (
                        stats.mass_area_rank,
                        stats.density_cv,
                        stats.overlaps,
                        ticks,
                    )
                })
                .collect();
            print_rows(name, Joining::Overlay(overlay), &rows);
            let lowest = rows.iter().map(|r| r.0).fold(f32::INFINITY, f32::min);
            println!("{name} + {}: lowest {lowest:.5}", overlay.label());
            for (k, row) in rows.iter().enumerate() {
                assert!(
                    holds_the_bar(row.0),
                    "{name} + {}: start {k} reads {:.5}, under the bar",
                    overlay.label(),
                    row.0
                );
            }
        }
    }
}
