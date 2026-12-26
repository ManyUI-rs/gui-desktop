// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Tablet protocol events as the Wayland glue reads them, before they are
//! assembled into frames and located: plain values, no Wayland type.

use super::event::{TabletId, TabletInfo, ToolId, ToolInfo};

/// One event of the tablet protocol (`tablet-v2`).
#[derive(Clone, Debug, PartialEq)]
pub enum RawPen {
    /// A tablet's description is complete (`done`).
    TabletAdded {
        tablet: TabletId,
        info: TabletInfo,
    },
    TabletRemoved {
        tablet: TabletId,
    },
    /// A tool's description is complete (`done`).
    ToolAdded {
        tool: ToolId,
        info: ToolInfo,
    },
    ToolRemoved {
        tool: ToolId,
    },
    /// An event of a tool, held until its frame.
    Tool {
        tool: ToolId,
        event: ToolEvent,
    },
}

/// An event of a tool (`zwp_tablet_tool_v2`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToolEvent {
    /// Over a surface of this client: `ours` when it is the window's.
    ProximityIn {
        tablet: TabletId,
        ours: bool,
    },
    ProximityOut,
    Down,
    Up,
    /// Surface-local, in logical pixels.
    Motion {
        x: f64,
        y: f64,
    },
    /// From 0 to 65535.
    Pressure(u32),
    /// From 0 to 65535.
    Distance(u32),
    /// Degrees.
    Tilt {
        x: f64,
        y: f64,
    },
    Button {
        button: u32,
        pressed: bool,
    },
    Frame {
        time_ms: u32,
    },
}

/// Where tablet events come from: the compositor, or a test.
pub trait PenSource {
    /// Append the events received since the last call, in order, without
    /// blocking.
    fn read(&mut self, out: &mut Vec<RawPen>);

    /// Why events stopped coming promptly, given once: the reader thread
    /// ended on an error.
    fn failure(&mut self) -> Option<std::io::Error> {
        None
    }
}
