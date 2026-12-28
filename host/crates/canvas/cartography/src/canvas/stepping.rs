use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use seiche::Physics;

use super::elapsed::FrameElapsed;
use super::{Canvas, ElapsedStepReport};

#[derive(Default)]
pub(super) struct Stepping {
    arrived: Arc<AtomicU64>,
    read: Option<[u64; 3]>,
}

impl Stepping {
    pub(super) fn counting(&self, wake: armillary::Wake) -> armillary::Wake {
        let arrived = self.arrived.clone();
        Arc::new(move || {
            arrived.fetch_add(1, Ordering::Release);
            wake();
        })
    }
}

impl Canvas {
    pub(super) fn step_physics(&mut self, elapsed: Option<&FrameElapsed>) -> bool {
        let arrived = self.stepping.arrived.load(Ordering::Acquire);
        let report = if self.positions_are_current(arrived) {
            ElapsedStepReport {
                settling: self.physics.is_settling(),
                ..ElapsedStepReport::default()
            }
        } else {
            self.prepare_summary_step();
            let report = match elapsed {
                Some(elapsed) => {
                    self.physics
                        .advance_elapsed(&mut self.view, elapsed.physics, elapsed.config)
                },
                None => ElapsedStepReport {
                    settling: self.physics.advance_frame(&mut self.view),
                    ..ElapsedStepReport::default()
                },
            };
            self.carry_summary_riders();
            self.apply_strategy_to_view();
            self.stepping.read = Some([self.physics.edits(), self.view.edits(), arrived]);
            report
        };
        if elapsed.is_some() {
            self.elapsed_step = Some(report);
        }
        report.settling
    }

    fn positions_are_current(&self, arrived: u64) -> bool {
        let answers = if self.physics.runs_inline() {
            !self.physics.is_settling()
        } else {
            !matches!(&*self.physics, Physics::Remote(_))
        };
        let now = [self.physics.edits(), self.view.edits(), arrived];
        answers && self.stepping.read == Some(now)
    }
}

#[cfg(all(test, feature = "physics-engine"))]
mod tests {
    use std::time::{Duration, Instant};

    use euclid::default::Point2D;
    use kernel::graph::NodeKey;

    use super::*;

    fn rested(offload: bool) -> (Canvas, NodeKey) {
        let mut canvas = Canvas::with_sample_graph();
        canvas.resize(800, 600);
        if offload {
            canvas.offload_physics(Arc::new(|| {}));
        }
        canvas.park_physics();
        rest(&mut canvas);
        let page = canvas.graph().nodes().next().unwrap().0;
        (canvas, page)
    }

    fn rest(canvas: &mut Canvas) {
        let give_up = Instant::now() + Duration::from_secs(20);
        let mut quiet = 0;
        while quiet < 20 {
            let before = canvas.stepping.read;
            canvas.frame(800, 600);
            let still = canvas.stepping.read == before && !canvas.is_settling();
            quiet = if still { quiet + 1 } else { 0 };
            assert!(Instant::now() < give_up, "the map comes to rest");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_resting_map_reads_no_positions_and_wakes_for_a_command() {
        for offload in [false, true] {
            let (mut canvas, page) = rested(offload);
            let (read, places) = (canvas.stepping.read, canvas.places.revision());
            canvas.camera.offset.0 += 30.0;
            canvas.select_only(page);
            for at in 1..4 {
                canvas.frame(800, 600);
                canvas.frame_at(800, 600, Duration::from_millis(at), Default::default());
            }
            assert_eq!(canvas.stepping.read, read);
            assert_eq!(canvas.places.revision(), places);
            assert!(!canvas.elapsed_step_report().unwrap().settling);

            canvas.physics.seed(vec![(page, Point2D::new(450.0, -210.0))]);
            canvas.park_physics();
            rest(&mut canvas);
            assert_ne!(canvas.stepping.read, read);
            let at = canvas.places.get(page).unwrap();
            assert!((at - Point2D::new(450.0, -210.0)).length() < 1.0, "{at:?}");
        }
    }

    #[test]
    fn a_paused_arrangement_holds_its_places_across_quiet_frames() {
        let (mut canvas, page) = rested(false);
        canvas.set_physics_paused(true);
        let home = kernel::geometry::PortablePoint::new(77.0, 88.0);
        canvas.land_paused_positions(&[(page, home)]);
        rest(&mut canvas);
        assert_eq!(canvas.places.get(page), Some(Point2D::new(77.0, 88.0)));
        canvas.view.set_position(page, Point2D::new(-5.0, -5.0));
        rest(&mut canvas);
        assert_eq!(canvas.places.get(page), Some(Point2D::new(77.0, 88.0)));
    }
}
