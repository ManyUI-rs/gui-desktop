// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Tablet protocol events assembled into the host's pen events.
//!
//! A tool's events are held until its `frame`, then the frame is turned
//! into pen events as a whole, located with the tool's last position over
//! the frame on screen. To the host, a drawing area is the whole surface:
//! events outside every area are dropped, and entering or leaving an area
//! is reported as proximity (and tip) in or out, so that each tool's
//! events stay well formed (see [`super::PenEvent`]).

use std::collections::BTreeMap;

use super::event::{PenEvent, PenPosition, TabletId, ToolId};
use super::locate::Locate;
use super::raw::{RawPen, ToolEvent};

/// Most events of one tool held before its frame; more are dropped, so
/// that a frame that never ends cannot grow without bound.
pub const MAX_PENDING: usize = 1024;

/// The largest pressure and distance the protocol reports.
const AXIS_MAX: f64 = 65_535.0;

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

    /// Take one protocol event; append to `out` the pen events it
    /// completes, located with `locate` (the frame on screen now).
    pub fn feed(&mut self, raw: RawPen, locate: &dyn Locate, out: &mut Vec<PenEvent>) {
        match raw {
            RawPen::TabletAdded { tablet, info } => {
                out.push(PenEvent::TabletAdded { tablet, info })
            }
            RawPen::TabletRemoved { tablet } => out.push(PenEvent::TabletRemoved { tablet }),
            RawPen::ToolAdded { tool, info } => {
                self.tools.entry(tool).or_default();
                out.push(PenEvent::ToolAdded { tool, info });
            }
            RawPen::ToolRemoved { tool } => {
                if let Some(mut state) = self.tools.remove(&tool) {
                    let start = out.len();
                    leave(tool, &mut state, out);
                    if out.len() > start {
                        out.push(PenEvent::Frame {
                            tool,
                            time_ms: state.time_ms,
                        });
                    }
                }
                out.push(PenEvent::ToolRemoved { tool });
            }
            RawPen::Tool {
                tool,
                event: ToolEvent::Frame { time_ms },
            } => {
                let state = self.tools.entry(tool).or_default();
                state.time_ms = time_ms;
                let start = out.len();
                frame(tool, state, locate, out);
                if out.len() > start {
                    out.push(PenEvent::Frame { tool, time_ms });
                }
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
fn frame(tool: ToolId, state: &mut Tool, locate: &dyn Locate, out: &mut Vec<PenEvent>) {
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
    match (at, state.tablet) {
        (Some(at), Some(tablet)) => inside(tool, tablet, state, &at, &changes, out),
        _ => leave(tool, state, out),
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
