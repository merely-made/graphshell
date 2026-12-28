use super::CameraView;
use super::camera_host::FitHost;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CanvasCommand {
    Pan {
        dx: f32,
        dy: f32,
    },
    Zoom {
        delta: f32,
    },
    SetZoom {
        zoom: f32,
    },
    Fit,
    FitVisible,
    FitSelection,
    SetMapFocus(bool),
    RestoreArrangement,
    SetPhysicsPaused(bool),
    TogglePhysics,
    ResetToSeed,
    SetSeed,
    RestoreRecipeSeed,
    DismissRetained,
    ToggleForegroundPin,
    GrowTiles,
    ShrinkTiles,
    ToggleTerritory,
    ToggleSuggestions,
}

impl CanvasCommand {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pan { dx, .. } if dx < 0.0 => "Pan left",
            Self::Pan { dx, .. } if dx > 0.0 => "Pan right",
            Self::Pan { dy, .. } if dy < 0.0 => "Pan up",
            Self::Pan { .. } => "Pan down",
            Self::Zoom { delta } if delta >= 0.0 => "Zoom in",
            Self::Zoom { .. } => "Zoom out",
            Self::SetZoom { .. } => "Set zoom",
            Self::Fit => "Fit graph",
            Self::FitVisible => "Fit visible graph",
            Self::FitSelection => "Fit selection",
            Self::SetMapFocus(true) => "Focus neighbors",
            Self::SetMapFocus(false) => "Leave focus",
            Self::RestoreArrangement => "Restore arrangement",
            Self::SetPhysicsPaused(true) => "Pause physics",
            Self::SetPhysicsPaused(false) => "Play physics",
            Self::TogglePhysics => "Pause or resume physics",
            Self::ResetToSeed => "Reset to seed",
            Self::SetSeed => "Set seed",
            Self::RestoreRecipeSeed => "Restore recipe seed",
            Self::DismissRetained => "Dismiss retained",
            Self::ToggleForegroundPin => "Foreground pin",
            Self::GrowTiles => "Grow tiles",
            Self::ShrinkTiles => "Shrink tiles",
            Self::ToggleTerritory => "Territory",
            Self::ToggleSuggestions => "Suggestions",
        }
    }

    pub fn apply<H: FitHost>(self, host: &mut H, viewport: (u32, u32)) {
        let centre = (viewport.0 as f32 * 0.5, viewport.1 as f32 * 0.5);
        match self {
            Self::Pan { dx, dy } => host.pan_step(dx, dy),
            Self::Zoom { delta } => host.wheel_zoom_px(centre, delta),
            Self::SetZoom { zoom } => {
                let before = host.camera();
                let (low, high) = host.zoom_range();
                host.set_camera(CameraView {
                    zoom: zoom.clamp(low, high),
                    ..before
                });
                let zoom = host.camera().zoom;
                let scale = zoom / before.zoom;
                host.set_camera(CameraView {
                    offset: (
                        centre.0 - (centre.0 - before.offset.0) * scale,
                        centre.1 - (centre.1 - before.offset.1) * scale,
                    ),
                    zoom,
                });
            },
            Self::Fit => {
                host.fit_to_content();
                host.set_view_follow(true);
            },
            Self::FitVisible => host.fit_visible(),
            Self::FitSelection => host.fit_selection(),
            Self::SetMapFocus(active) => host.set_map_focus(active),
            Self::RestoreArrangement => host.restore_arrangement(),
            Self::SetPhysicsPaused(paused) => host.set_physics_paused(paused),
            Self::TogglePhysics => {
                let paused = host.physics_paused();
                host.set_physics_paused(!paused);
            },
            Self::ResetToSeed => host.reset_to_seed(),
            Self::SetSeed => host.set_seed(),
            Self::RestoreRecipeSeed => host.restore_recipe_seed(),
            Self::DismissRetained => host.dismiss_all_retained(),
            Self::ToggleForegroundPin => host.toggle_selection_foreground_pin(),
            Self::GrowTiles => host.resize_selected_tiles(1.25),
            Self::ShrinkTiles => host.resize_selected_tiles(0.8),
            Self::ToggleTerritory => host.toggle_territory_field(),
            Self::ToggleSuggestions => host.toggle_suggestions(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Canvas;

    #[test]
    fn every_verb_has_one_distinct_label() {
        let verbs = [
            CanvasCommand::Pan { dx: -1.0, dy: 0.0 },
            CanvasCommand::Pan { dx: 1.0, dy: 0.0 },
            CanvasCommand::Pan { dx: 0.0, dy: -1.0 },
            CanvasCommand::Pan { dx: 0.0, dy: 1.0 },
            CanvasCommand::Zoom { delta: 1.0 },
            CanvasCommand::Zoom { delta: -1.0 },
            CanvasCommand::SetZoom { zoom: 1.0 },
            CanvasCommand::Fit,
            CanvasCommand::FitVisible,
            CanvasCommand::FitSelection,
            CanvasCommand::SetMapFocus(true),
            CanvasCommand::SetMapFocus(false),
            CanvasCommand::RestoreArrangement,
            CanvasCommand::SetPhysicsPaused(true),
            CanvasCommand::SetPhysicsPaused(false),
            CanvasCommand::TogglePhysics,
            CanvasCommand::ResetToSeed,
            CanvasCommand::SetSeed,
            CanvasCommand::RestoreRecipeSeed,
            CanvasCommand::DismissRetained,
            CanvasCommand::ToggleForegroundPin,
            CanvasCommand::GrowTiles,
            CanvasCommand::ShrinkTiles,
            CanvasCommand::ToggleTerritory,
            CanvasCommand::ToggleSuggestions,
        ];
        let mut labels: Vec<_> = verbs.iter().map(|verb| verb.label()).collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), verbs.len());
        assert_eq!(CanvasCommand::ResetToSeed.label(), "Reset to seed");
    }

    #[test]
    fn set_zoom_lands_exactly_and_keeps_the_centre_world_point() {
        let mut canvas = Canvas::new();
        canvas.set_camera(CameraView {
            offset: (130.0, -40.0),
            zoom: 1.3,
        });
        let viewport = (800, 600);
        let world = |c: &Canvas| {
            let v = c.camera();
            ((400.0 - v.offset.0) / v.zoom, (300.0 - v.offset.1) / v.zoom)
        };
        let before = world(&canvas);
        for zoom in [1.0, 0.75, 0.5, 0.25, 0.1, 2.0] {
            CanvasCommand::SetZoom { zoom }.apply(&mut canvas, viewport);
            assert_eq!(canvas.camera().zoom, zoom);
            let after = world(&canvas);
            assert!((after.0 - before.0).abs() < 1e-3 && (after.1 - before.1).abs() < 1e-3);
        }
        CanvasCommand::SetZoom { zoom: 0.01 }.apply(&mut canvas, viewport);
        assert_eq!(canvas.camera().zoom, 0.1, "the canvas's range clamps it");
    }
}
