/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Cambium is a Genet-native reactive GUI toolkit. It diffs a [`meristem`] view
//! tree into Genet's mutable [`ScriptedDom`].
//! Cambium owns views, controls, message routing, and application state;
//! Genet owns the DOM, style, layout, paint, input, and accessibility passes.
//!
//! # Backend model
//!
//! Genet exposes one DOM node type, [`NodeId`](genet_scripted_dom::NodeId), so
//! Cambium uses a uniform element without browser-style node erasure or
//! downcasts. Mutations are applied eagerly to the `ScriptedDom`; Genet batches
//! them at its relayout boundary.
//!
//! [`GenetAppRunner`] retains application state and the view tree. Pointer,
//! hover, keyboard, and wheel events route through [`GenetCtx`] using Meristem's
//! message cycle. Focus, composition, standard form controls, keyed movement,
//! overlays, grids, menus, and searchable action lists are provided here while
//! platform event translation and presentation remain host responsibilities.

use std::cell::RefCell;
use std::rc::Rc;

use genet_scripted_dom::ScriptedDom;
use layout_dom_api::{LocalName, Namespace, QualName};

mod action_list;
mod arrangement;
mod atlas;
mod backdrop_scene;
mod block_editor;
mod command_menu_bar;
mod command_surface;
mod component;
pub mod composition;
pub mod composition_scheduler;
pub mod control_sheets;
pub mod control_token_settings;
pub mod reactive_diagnostics;
pub use control_sheets::{
    CONTROL_SHEETS, CONTROLS_CSS, ControlSheet, ControlToken, ControlTokenKind, control_token,
    control_token_overrides,
};
pub use backdrop_scene::{BACKDROP_SCENE_CSS, BackdropSceneEvent, backdrop_scene_reading};
pub use block_editor::{BlockEditor, EditOutcome, EditorFactory};
mod context;
mod controls;
mod detail_panel;
mod detail_popover;
mod focus_card;
mod forme_swatch;
pub use forme_swatch::{FormeSwatch, FormeSwatchCell, FormeSwatchTile, forme_swatch};
mod scope_field;
pub use scope_field::{ScopeField, ScopeFieldCommand, scope_field_controls};
mod disclosure;
mod editor;
mod element;
mod event;
mod events;
mod face;
mod file;
mod focus;
mod focus_request;
mod focusable;
mod fold_projection;
mod frisket;
mod frisket_presentation;
mod graph_canvas;
mod grid;
#[cfg(feature = "highlight")]
mod highlight;
mod hover;
mod key;
mod keyed;
mod menu;
mod multi;
mod opened_link;
mod optional_action;
mod overlay;
mod overlay_surface;
mod paged_list;
#[cfg(feature = "persona-picker")]
pub mod persona_picker;
mod pod;
mod pointer;
mod popover;
mod portable;
pub mod projection_table;
mod propagation;
mod radio;
mod range_scrubber;
mod reorderable_list;
mod resize_handle;
mod runner;
mod sectioned_list;
mod select;
mod selection_bar;
mod setting_row;
mod setting_row_managed;
mod setting_row_session;
mod setting_row_typed;
mod shell;
mod slider;
mod splice;
mod split;
mod status_bar;
mod status_note;
mod styled_field;
mod summary_body;
mod surface;
mod tabs;
mod tags;
mod text;
mod title_bar;
mod validation_finding;
mod value;
mod wheel;
mod workspace;

#[cfg(test)]
mod event_layer_tests;
#[cfg(test)]
mod tests;

pub use action_list::{ActionItem, ActionListEvent, ActionListState, action_list};
pub use arrangement::{arrangement, placed, placed_with};
pub use atlas::{
    GraphCanvasAtlas, GraphCanvasAtlasCallout, GraphCanvasAtlasCompoundOutline,
    GraphCanvasAtlasField, GraphCanvasAtlasPaint, GraphCanvasAtlasProjectedCompoundPath,
    GraphCanvasAtlasProjectedShape, GraphCanvasAtlasRoute, GraphCanvasAtlasView,
};
pub use opened_link::{LinkMemberAction, LinkMemberTarget, OpenedLinkEvent, opened_link_swatch};
// The command set lives in its own crate so hosts without Cambium share it (SE45 to SE48).
pub use command_menu_bar::{COMMAND_MENU_BAR_CSS, CommandMenuBarState, command_menu_bar};
pub use command_surface::{
    CommandEvent, CommandItem, CommandState, CommandSurfaceKind, command_menu, command_palette,
    command_picker, command_surface,
};
pub use component::{COMPONENT_PROBE_ATTR, Component, ComponentView, component};
pub use context::GenetCtx;
pub use detail_panel::{DetailRow, DetailSection, detail_panel};
pub use detail_popover::{
    DetailPopoverEvent, DetailPopoverMode, DetailPopoverState, detail_popover, detail_popover_panel,
};
pub use disclosure::{
    AccordionConfig, AccordionItem, AccordionMode, AccordionState, DisclosureState, TreeItem,
    TreeSelectionMode, TreeState, accordion, accordion_with, disclosure, disclosure_trigger,
    disclosure_with, tree_view,
};
pub use editor::{EditHistory, History, pair_close, wrap_selection};
pub use graph_canvas::{
    GRAPH_CANVAS_SWATCH_CSS, GraphAtlasEvent, GraphCanvasEdge, GraphCanvasEvent, GraphCanvasInput,
    GraphCanvasNode, GraphCanvasNodeDrag, GraphCanvasNodeFootprint, GraphCanvasNodeRegion,
    GraphCanvasRelation, GraphCanvasSubgraph, GraphCanvasSwatch, GraphLabelPlacement,
    graph_atlas_swatch, graph_canvas, graph_canvas_swatch, graph_canvas_swatch_with_drag,
    graph_canvas_swatch_with_drag_and_relations, graph_canvas_swatch_with_focus,
    graph_canvas_swatch_with_focus_and_drag, graph_canvas_swatch_with_focus_and_drag_and_relations,
    graph_canvas_with_wheel,
};
pub use grid::{
    GridBand, GridCell, GridFocus, GridHeading, GridOptions, GridRowKey, GridView, data_grid,
    data_grid_banded, data_grid_keyed, data_grid_with,
};
pub use hest::catalogue;
pub use hest::menu::{Command, CommandChoices, CommandSet, MenuSession};
pub use hest::{EffectClass, Invocation, Outcome};
pub use menu::{MENU_CLASS, MENU_ROW_ACTIVE_CLASS, MENU_ROW_CLASS, menu};
pub use setting_row::setting_row;
pub use setting_row_managed::{SettingRowEvent, setting_row_managed};
pub use setting_row_session::{
    SettingRowAckDisposition, SettingRowFailureKind, SettingRowObservation, SettingRowPhase,
    SettingRowSession, SettingRowSnapshot,
};
// Re-export the grid's spec types from Sprigging so a host building a `data_grid`
// needs no second direct `sprigging` dependency. The grid widget's home
// is here; its column model rides along.
pub use controls::{
    CaretAffinity, CaretMove, CaretPosition, CaretSelection, CheckElement, Checkbox,
    ClipboardCommand, Composition, SINGLE_LINE_FIELD_STYLE, TextCommand, TextField, TextFieldMode,
    TextInput, button, button_with, checkbox, checkbox_disabled, checkbox_typed,
    clipboard_command_from_key, text_command_from_key, text_field, text_field_typed, textarea,
    textarea_typed, toggle,
};
// The host-implemented clipboard the text fields code against.
pub use backstep::{Clipboard, ClipboardError, NoClipboard};
pub use element::{El, Element, ElementView, el};
pub use event::{OnClick, OnClickState, PointerClick, clickable, on_click};
pub use events::{CAMBIUM_OWNER, NativeOwner};
pub use focus::{FocusEvent, FocusPhase, OnFocus, OnFocusState, on_focus};
pub use focus_request::{FocusRequest, FocusRequestState, request_focus};
pub use focusable::{Focusable, FocusableState, focusable, focusable_if};
pub use fold_projection::{
    FOLD_GUTTER_CLASS, FOLD_LINE_CLASS, FOLD_MARKER_ACCESSIBLE_LABEL, FOLD_MARKER_CLASS,
    FOLD_ROW_CLASS, FOLD_ROWS_CSS, FoldProjection, FoldProjectionError, FoldProjectionLine,
    FoldProjectionSegment, FoldRange, fold_projection,
};
#[cfg(feature = "highlight")]
pub use highlight::{
    Highlight, SYNTAX_HIGHLIGHT_CSS, code_styles, entity_styles, highlighted_code,
    highlighted_text_field, highlighted_textarea, note_styles, role_class, styles_for, syntax_css,
    syntax_css_with,
};
pub use hover::{HoverEvent, HoverPhase, OnHover, OnHoverState, on_hover};
pub use key::{CompositionEvent, Key, KeyEvent, Modifiers, NamedKey, OnKey, OnKeyState, on_key};
pub use keyed::Keyed;
pub use multi::{GenetMultiRunner, ProjectionId};
pub use optional_action::{Action, OptionalAction};
pub use overlay::{Placement, anchor_point, anchor_point_clamped, overlay_at, overlay_rect};
pub use overlay_surface::{OverlayDismiss, OverlayRole, OverlaySurface, overlay_surface};
pub use pod::{GenetElement, GenetElementMut};
pub use pointer::{OnPointer, PointerButton, PointerEvent, PointerPhase, on_pointer};
pub use portable::{PortableKeyed, PortableKeyedState};
mod retained_composition;
mod retained_mount;
pub use propagation::Propagation;
pub use radio::{RadioGroup, RadioOption, radio_group, radio_options};
pub use range_scrubber::{RangeScrubber, RangeScrubberEvent, RangeScrubberPin, range_scrubber};
pub use reorderable_list::{
    ReorderItem, ReorderMove, ReorderState, reorderable_list, reorderable_list_with,
};
pub use resize_handle::{RESIZE_HANDLE_CSS, ResizeBounds, ResizeHandleEvent, resize_handle};
pub use retained_composition::{
    ComponentRoute, ComponentRouteSnapshot, ErasedComponentView, LifecycleEvent,
    LifecycleEventSink, LifecycleRefusal, RetainedComponentFactory, RetainedComposition,
    RetainedState,
};
pub use retained_mount::{RetainedMount, RetainedMountView};
pub use runner::{FocusExit, GenetAppRunner, PreparationPurpose};
pub use select::{SelectState, select};
pub use selection_bar::{
    Orientation, SelectionBarConfig, SelectionBarKind, SelectionItem, SelectionState,
    TabActivation, filter_chips, segmented_control, selection_bar, tab_bar,
};
pub use slider::{Slider, slider};
pub use splice::GenetChildrenSplice;
pub use sprigging::{
    AngleStrip, AngleStripMark, ColorF, DimensionLine, DimensionLineTraversal, GraphCanvas,
    GraphViewport, GridColumn, GridSpec, RelationLine,
};
pub use status_note::{status_note, status_note_labelled};
pub use styled_field::{
    FIELD_CARET_CLASS, FIELD_PREEDIT_CLASS, FieldChild, StyleRange, caret_field_children,
    caret_text_field, styled_text_children, styled_text_field, styled_textarea,
};
pub use summary_body::{SummaryBody, summary_body};
// Per-tag element-view helpers: `div`, `span`, `p`, `input`, `label`, `a`,
// `h1`/`h2`/`h3`, `ul`/`ol`/`li`. (No `button` here — `controls::button` is the
// button view, with a handler.)
pub use face::{FACE_CLASS, face};
pub use file::{
    FileEvent, FileFilter, FileRequest, OpenFile, OpenFileState, OpenedFile, open_file,
};
pub use frisket::{
    DividerTarget, FRISKET_CSS, FRISKET_TILE_ATTR, PaneView, Slot, SlotKind, close_target,
    content_target, decode_pane_path, divider_target, encode_pane_path, frisket, frisket_with,
    frisket_with_current, frisket_with_faces, frisket_with_marks, frisket_with_tab_policy,
    slot_kind, stack_target, tab_drop_index, tab_target,
};
pub use frisket_presentation::frisket_presented_with;
pub use paged_list::{PagedWindow, shell_paged_list};
pub use popover::{
    POPOVER_CSS, Popover, PopoverEvent, PopoverPlacement, PopoverState, PopoverView, popover,
};
pub use sectioned_list::{ListRow, ListRowKind, ListSection, sectioned_list};
pub use shell::{
    SHELL_CSS, ShellControl, ShellDensity, ShellMetrics, ShellSlot, shell_activity_control,
    shell_activity_rail, shell_control, shell_document_rail, shell_face_control,
    shell_navigation_item, shell_popup, shell_projection_switch, shell_source_binding,
    shell_toolbar,
};
pub use split::{Split, SplitAxis, split};
pub use status_bar::{
    STATUS_BAR_CSS, StatusBar, StatusBarEvent, StatusBarState, StatusChip, StatusSeverity,
    StatusView, status_bar,
};
pub use surface::{
    ContainedSession, MereFocus, ResolvedSurfaceEvent, RetainedSurfaceSession, RunnerSurfaceSession,
    SessionFailure, SurfaceActionChoice, SurfaceActionField, SurfaceActionInput,
    SurfaceActionOffer, SurfaceActionSubmission, SurfaceActions, SurfaceControl,
    SurfaceControlKind, SurfaceControlOption, SurfaceControlSubmission, SurfaceControlValue,
    SurfaceControls, SurfaceEffect, SurfaceRecord, SurfaceSearch, SurfaceSearchActivation,
    SurfaceSearchQuery, SurfaceSearchRow, SurfaceSearchRows, SurfaceViewport, STALE_CONTROLS,
    STALE_SEARCH,
};
pub use tabs::{
    TabAccentColors, TabBar, TabBarNames, TabItem, TabMark, TabStrip, TabStripPolicy, tab_bar_view,
    tab_strip, tab_strip_closable, tab_strip_items,
};
pub use tags::*;
pub use text::text;
pub use title_bar::{TITLE_BAR_CSS, TitleBarSlot, title_bar};
pub use validation_finding::{ValidationEvidence, ValidationFinding, validation_finding_panel};
pub use value::{OnValue, OnValueState, ValueEvent, on_value};
pub use wheel::{OnWheel, WheelEvent, on_wheel};
pub use workspace::{
    INSTRUMENT_CSS, WORKSPACE_CSS, WorkspaceModel, WorkspacePaneStatus, composited_slots,
    workspace_pane_header, workspace_view, workspace_view_presented_with_marks,
    workspace_view_with_marks,
};

// Compatibility aliases for consumers that still use the pre-extraction
// backend names. New code should use the canonical `Genet*` names above.
#[deprecated(note = "renamed to GenetCtx")]
pub use context::GenetCtx as ServalCtx;
#[deprecated(note = "renamed to GenetMultiRunner")]
pub use multi::GenetMultiRunner as ServalMultiRunner;
#[deprecated(note = "renamed to GenetElement")]
pub use pod::GenetElement as ServalElement;
#[deprecated(note = "renamed to GenetElementMut")]
pub use pod::GenetElementMut as ServalElementMut;
#[deprecated(note = "renamed to GenetAppRunner")]
pub use runner::GenetAppRunner as ServalAppRunner;
#[deprecated(note = "renamed to GenetChildrenSplice")]
pub use splice::GenetChildrenSplice as ServalChildrenSplice;

// The generic, backend-agnostic composition vocabulary from `meristem`. These
// views are parametric over any `Context: ViewPathTracker`, so they work over
// `GenetCtx` without backend-specific adapters; re-exported here so chrome authors can
// reach the whole vocabulary from `cambium` without a second `use`. The
// `View`/`MessageResult` core traits come along so `impl View<…, GenetCtx, …>`
// return types and the action path can be named from this crate alone.
pub use meristem::{
    AnyView, Lens, MessageResult, View, lens, map_action, map_message_result, map_state, memoize,
};

/// The HTML namespace. Cambium views build elements in this namespace, matching
/// `xilem_web`'s `HTML_NS`.
pub const HTML_NS: &str = "http://www.w3.org/1999/xhtml";

/// A shared, mutable handle to the document every view in a tree mutates.
///
/// [`GenetAppRunner`] owns scheduling around this shared handle.
pub type DomHandle = Rc<RefCell<ScriptedDom>>;

/// Build an HTML-namespaced [`QualName`] for `local` (no prefix).
pub fn html_qual(local: &str) -> QualName {
    QualName::new(None, Namespace::from(HTML_NS), LocalName::from(local))
}

/// Build an unnamespaced [`QualName`] for an attribute named `local`.
///
/// HTML attributes are in the null namespace (mirroring how `set_attribute`
/// works in the browser), distinct from the element's HTML namespace.
pub fn attr_qual(local: &str) -> QualName {
    QualName::new(None, Namespace::from(""), LocalName::from(local))
}

mod reading_find;
mod reading_toolbar;
pub use reading_find::{
    ReadEvent, ReadFind, find_failed, find_field, find_key, find_row, find_status, is_find_shortcut,
};
pub use reading_toolbar::{
    ReadCommand, ReadIdentity, RelationshipPreviewCommand, read_toolbar,
    read_toolbar_with_identity, read_toolbar_with_trailing, relationship_preview,
};
pub mod scope_navigation;

pub use focus_card::{
    FocusCardCommand, FocusCardDeck, FocusCardInfo, context_graph_swatch, focus_card,
    focus_card_with_body,
};
