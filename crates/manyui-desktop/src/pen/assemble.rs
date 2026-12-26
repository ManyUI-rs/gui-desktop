// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Tablet protocol events assembled into the host's pen events.
//!
//! A tool's events are held until its `frame`, then the frame is turned
//! into pen events as a whole, located with the tool's last position over
//! the frame on screen. To the host, a drawing area is the whole surface:
//! entering or leaving an area is reported as proximity (and tip) in or
//! out, so that each tool's events stay well formed (see
//! [`super::PenEvent`]).
//!
//! Outside every drawing area the tool is the pointer, as GTK and Qt treat
//! a tablet tool outside a canvas: motion is the pointer's hover, tip down
//! and up its primary button, and leaving proximity or the window its
//! leave ([`Pointer`]). A compositor that sends a client tablet events no
//! longer emulates the pointer for that tool, so without this a pen could
//! not click a button. Where the tip goes down decides until it comes up:
//! over an area a stroke, which the pointer never sees, even where it
//! leaves the area; elsewhere the pointer's press, which the host never
//! sees as pen events, even over an area.

use std::collections::BTreeMap;

use super::event::{PenEvent, PenPosition, TabletId, ToolId};
use super::locate::Locate;
use super::raw::{RawPen, ToolEvent};
use crate::pointer::Pointer;

/// Most events of one tool held before its frame; more are dropped, so
/// that a frame that never ends cannot grow without bound.
pub const MAX_PENDING: usize = 1024;

/// The largest pressure and distance the protocol reports.
const AXIS_MAX: f64 = 65_535.0;

/// What the tip went down on, until it comes up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grab {
    /// A drawing area: a stroke, pen events only.
    Stroke,
    /// Outside every area: the pointer's press, pointer events only.
    Pointer,
}

/// What a frame gives, in order: pen events for the host, or the
/// pointer's events outside every drawing area, which go where the
/// mouse's go.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PenOutput {
    /// For [`crate::Application::pen`].
    Pen(PenEvent),
    /// For the surface, as the mouse's ([`Pointer::apply`]).
    Pointer(Pointer),
}

#[derive(Debug, Default)]
struct Tool {
    tablet: Option<TabletId>,
    /// In proximity over the window's surface.
    ours: bool,
    /// The last surface-local position, in logical pixels.
    position: Option<(f64, f64)>,
    down: bool,
    pending: Vec<ToolEvent>,
    /// What the host was told: in proximity, tip down.
    shown_in: bool,
    shown_down: bool,
    /// What the tip is down on.
    grab: Option<Grab>,
    /// What the pointer was told: where the tool is, button down.
    pointer_in: bool,
    pointer_down: bool,
    /// The last frame's time, for the frame closing a removal.
    time_ms: u32,
}

/// What a frame changed.
#[derive(Default)]
struct FrameChanges {
    saw_down: bool,
    moved: bool,
    pressure: Option<u32>,
    distance: Option<u32>,
    tilt: Option<(f64, f64)>,
    buttons: Vec<(u32, bool)>,
}

/// The pen state of a window.
#[derive(Debug, Default)]
pub struct Assembler {
    tools: BTreeMap<ToolId, Tool>,
}

impl Assembler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Take one protocol event; append to `out` the pen and pointer
    /// events it completes, located with `locate` (the frame on screen
    /// now).
    pub fn feed(&mut self, raw: RawPen, locate: &dyn Locate, out: &mut Vec<PenOutput>) {
        match raw {
            RawPen::TabletAdded { tablet, info } => {
                out.push(PenOutput::Pen(PenEvent::TabletAdded { tablet, info }));
            }
            RawPen::TabletRemoved { tablet } => {
                out.push(PenOutput::Pen(PenEvent::TabletRemoved { tablet }));
            }
            RawPen::ToolAdded { tool, info } => {
                self.tools.entry(tool).or_default();
                out.push(PenOutput::Pen(PenEvent::ToolAdded { tool, info }));
            }
            RawPen::ToolRemoved { tool } => {
                if let Some(mut state) = self.tools.remove(&tool) {
                    let (mut pen, mut pointer) = (Vec::new(), Vec::new());
                    leave(tool, &mut state, &mut pen);
                    // A press cut short hits nothing: left first.
                    hover_out(&mut state, &mut pointer);
                    release(&mut state, &mut pointer);
                    emit(tool, state.time_ms, pen, pointer, false, out);
                }
                out.push(PenOutput::Pen(PenEvent::ToolRemoved { tool }));
            }
            RawPen::Tool {
                tool,
                event: ToolEvent::Frame { time_ms },
            } => {
                let state = self.tools.entry(tool).or_default();
                state.time_ms = time_ms;
                frame(tool, state, locate, out);
            }
            RawPen::Tool { tool, event } => {
                let pending = &mut self.tools.entry(tool).or_default().pending;
                if pending.len() < MAX_PENDING {
                    pending.push(event);
                }
            }
        }
    }
}

/// Apply a frame's events to the tool's state and report it.
fn frame(tool: ToolId, state: &mut Tool, locate: &dyn Locate, out: &mut Vec<PenOutput>) {
    let mut changes = FrameChanges::default();
    for event in std::mem::take(&mut state.pending) {
        match event {
            ToolEvent::ProximityIn { tablet, ours } => {
                state.tablet = Some(tablet);
                state.ours = ours;
            }
            ToolEvent::ProximityOut => {
                state.ours = false;
                state.position = None;
                state.down = false;
            }
            ToolEvent::Down => {
                state.down = true;
                changes.saw_down = true;
            }
            ToolEvent::Up => state.down = false,
            ToolEvent::Motion { x, y } => {
                state.position = Some((x, y));
                changes.moved = true;
            }
            ToolEvent::Pressure(value) => changes.pressure = Some(value),
            ToolEvent::Distance(value) => changes.distance = Some(value),
            ToolEvent::Tilt { x, y } => changes.tilt = Some((x, y)),
            ToolEvent::Button { button, pressed } => changes.buttons.push((button, pressed)),
            ToolEvent::Frame { .. } => {}
        }
    }
    let at = state
        .position
        .filter(|_| state.ours)
        .and_then(|(x, y)| locate.locate(x, y));
    // The tip went down (a tap may go down and up within one frame): on
    // an area a stroke, elsewhere the pointer's press, until it is up.
    if state.grab.is_none() && (changes.saw_down || state.down) {
        state.grab = Some(if at.is_some() {
            Grab::Stroke
        } else {
            Grab::Pointer
        });
    }
    let (mut pen, mut pointer) = (Vec::new(), Vec::new());
    match (state.grab, at, state.tablet) {
        (Some(Grab::Stroke) | None, Some(at), Some(tablet)) => {
            hover_out(state, &mut pointer);
            inside(tool, tablet, state, &at, &changes, &mut pen);
        }
        // A stroke out of every area: closed for the host, as before,
        // and reopened where it comes back; never the pointer's.
        (Some(Grab::Stroke), _, _) => leave(tool, state, &mut pen),
        // Outside every area, or a press that began there.
        (Some(Grab::Pointer) | None, _, _) => {
            leave(tool, state, &mut pen);
            as_pointer(state, &changes, locate, &mut pointer);
        }
    }
    if !state.down {
        state.grab = None;
    }
    let entered = state.shown_in;
    emit(tool, state.time_ms, pen, pointer, entered, out);
}

/// Append a frame's pen events, closed by [`PenEvent::Frame`], and its
/// pointer events: the pointer's first where the tool is now over an
/// area (it left the pointer for the area), last otherwise (it left the
/// area for the pointer), so that the two never overlap.
fn emit(
    tool: ToolId,
    time_ms: u32,
    pen: Vec<PenEvent>,
    pointer: Vec<Pointer>,
    entered: bool,
    out: &mut Vec<PenOutput>,
) {
    if entered {
        out.extend(pointer.iter().copied().map(PenOutput::Pointer));
    }
    if !pen.is_empty() {
        out.extend(pen.into_iter().map(PenOutput::Pen));
        out.push(PenOutput::Pen(PenEvent::Frame { tool, time_ms }));
    }
    if !entered {
        out.extend(pointer.into_iter().map(PenOutput::Pointer));
    }
}

/// The tool as the pointer, as a mouse would be: where it is, then its
/// press, then its release. Out of proximity or over another surface of
/// the client, it leaves the window first, so that a press cut short
/// hits nothing.
fn as_pointer(
    state: &mut Tool,
    changes: &FrameChanges,
    locate: &dyn Locate,
    out: &mut Vec<Pointer>,
) {
    match state.position.filter(|_| state.ours) {
        Some((x, y)) => {
            if changes.moved || !state.pointer_in {
                let (x, y) = locate.surface(x, y);
                out.push(Pointer::Moved { x, y });
                state.pointer_in = true;
            }
        }
        None => hover_out(state, out),
    }
    if state.grab == Some(Grab::Pointer) && state.pointer_in && !state.pointer_down {
        out.push(Pointer::Button { pressed: true });
        state.pointer_down = true;
    }
    if !state.down {
        release(state, out);
    }
}

/// The pointer leaves the window, if it was told the tool is there.
fn hover_out(state: &mut Tool, out: &mut Vec<Pointer>) {
    if state.pointer_in {
        out.push(Pointer::Left);
        state.pointer_in = false;
    }
}

/// The pointer's button comes up, if it was told it went down.
fn release(state: &mut Tool, out: &mut Vec<Pointer>) {
    if state.pointer_down {
        out.push(Pointer::Button { pressed: false });
        state.pointer_down = false;
    }
}

/// A frame over a drawing area.
fn inside(
    tool: ToolId,
    tablet: TabletId,
    state: &mut Tool,
    at: &PenPosition,
    changes: &FrameChanges,
    out: &mut Vec<PenEvent>,
) {
    if !state.shown_in {
        out.push(PenEvent::ProximityIn {
            tool,
            tablet,
            at: at.clone(),
        });
        state.shown_in = true;
    }
    // A tap may go down and up within one frame.
    if (changes.saw_down || state.down) && !state.shown_down {
        out.push(PenEvent::TipDown {
            tool,
            at: at.clone(),
        });
        state.shown_down = true;
    }
    if changes.moved {
        out.push(PenEvent::Motion {
            tool,
            at: at.clone(),
        });
    }
    if let Some(value) = changes.pressure {
        out.push(PenEvent::Pressure {
            tool,
            pressure: f64::from(value.min(65_535)) / AXIS_MAX,
        });
    }
    if let Some(value) = changes.distance {
        out.push(PenEvent::Distance {
            tool,
            distance: f64::from(value.min(65_535)) / AXIS_MAX,
        });
    }
    if let Some((x, y)) = changes.tilt {
        out.push(PenEvent::Tilt { tool, x, y });
    }
    for &(button, pressed) in &changes.buttons {
        out.push(PenEvent::Button {
            tool,
            button,
            pressed,
        });
    }
    if state.shown_down && !state.down {
        out.push(PenEvent::TipUp { tool });
        state.shown_down = false;
    }
}

/// Outside every drawing area: close what the host was told.
fn leave(tool: ToolId, state: &mut Tool, out: &mut Vec<PenEvent>) {
    if state.shown_down {
        out.push(PenEvent::TipUp { tool });
        state.shown_down = false;
    }
    if state.shown_in {
        out.push(PenEvent::ProximityOut { tool });
        state.shown_in = false;
    }
}
