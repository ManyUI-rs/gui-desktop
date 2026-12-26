// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! What the host is told about pens (MUI-055).

/// A tablet, numbered by the window from 1 in the order the compositor
/// announced it; never reused while the window is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TabletId(pub u32);

/// A tool (a pen, its eraser end, a mouse on the tablet), numbered as
/// tablets are. The compositor announces each tool once it is first used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ToolId(pub u32);

/// What a tablet says of itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabletInfo {
    /// The device's name, if the compositor gave one.
    pub name: Option<String>,
    /// The USB vendor and product IDs, if known.
    pub usb_id: Option<(u32, u32)>,
    /// Local device paths, such as `/dev/input/event7`; never opened.
    pub paths: Vec<String>,
}

/// The kind of a tool.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ToolKind {
    /// A pen's tip.
    Pen,
    /// A pen's eraser end.
    Eraser,
    /// A brush.
    Brush,
    /// A pencil.
    Pencil,
    /// An airbrush.
    Airbrush,
    /// A finger on a touch tablet.
    Finger,
    /// A mouse on the tablet.
    Mouse,
    /// A lens cursor.
    Lens,
    /// A kind this version does not name.
    #[default]
    Unknown,
}

/// The axes a tool reports beyond its position.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Capabilities {
    /// Tilt, reported.
    pub tilt: bool,
    /// Pressure, reported.
    pub pressure: bool,
    /// Distance, reported.
    pub distance: bool,
    /// Rotation, not reported.
    pub rotation: bool,
    /// A slider, not reported.
    pub slider: bool,
    /// A wheel, not reported.
    pub wheel: bool,
}

/// What a tool says of itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolInfo {
    /// What the tool is.
    pub kind: ToolKind,
    /// The tool's hardware serial number, when the tablet reports one.
    pub serial: Option<u64>,
    /// Wacom's tool ID, when the tablet reports one.
    pub wacom_id: Option<u64>,
    /// The axes it reports.
    pub capabilities: Capabilities,
}

/// Where a pen is, over a drawing area of the frame on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct PenPosition {
    /// The drawing widget's ID.
    pub widget: String,
    /// In physical pixels of the window, as the canvas and the pointer.
    pub surface: (f64, f64),
    /// In the drawing area's own coordinates, each from 0 to 1, as the
    /// points of its strokes.
    pub area: (f64, f64),
}

/// A pen event (MUI-055): input to the host, never an intent. It
/// activates nothing; the host may add a point to its strokes and show
/// the document again.
///
/// Events come in frames, each closed by [`PenEvent::Frame`], and only
/// over a drawing area of the frame on screen: to the host the area is
/// the whole surface. A tool entering an area is
/// [`PenEvent::ProximityIn`], and [`PenEvent::TipDown`] if its tip is
/// already down; leaving it is [`PenEvent::TipUp`] if the tip was down,
/// then [`PenEvent::ProximityOut`]. So for each tool the host sees
/// `ProximityIn`, then any number of `TipDown` … `TipUp`, then
/// `ProximityOut`, always in that order. Rotation, slider and wheel are
/// not reported.
///
/// Outside every drawing area the pen is the window's pointer instead:
/// tip down and up are the primary button's press and release and its
/// motion the hover, through the same targets and gate as the mouse, and
/// leaving proximity clears the hover. Where the tip goes down decides
/// until it comes up: a stroke begun over an area never clicks, even
/// where it leaves the area, and a press begun outside never gives pen
/// events, even over an area.
///
/// In every variant, `tool` and `tablet` name the device, and `at` is the
/// tool's position in the frame.
#[allow(missing_docs)]
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub enum PenEvent {
    /// A tablet was connected, or was there when the window opened.
    TabletAdded { tablet: TabletId, info: TabletInfo },
    /// A tablet was disconnected.
    TabletRemoved { tablet: TabletId },
    /// A tool was first used on a tablet.
    ToolAdded { tool: ToolId, info: ToolInfo },
    /// A tool is gone, for example with its tablet.
    ToolRemoved { tool: ToolId },
    /// The tool came over a drawing area.
    ProximityIn {
        tool: ToolId,
        tablet: TabletId,
        at: PenPosition,
    },
    /// The tool left the drawing area or the tablet's range.
    ProximityOut { tool: ToolId },
    /// The tip touched the tablet.
    TipDown { tool: ToolId, at: PenPosition },
    /// The tip left the tablet.
    TipUp { tool: ToolId },
    /// The tool moved.
    Motion { tool: ToolId, at: PenPosition },
    /// The tip's pressure, from 0 to 1.
    Pressure { tool: ToolId, pressure: f64 },
    /// The tool's tilt from the tablet's normal, in degrees, positive to
    /// the right and towards the person.
    Tilt { tool: ToolId, x: f64, y: f64 },
    /// The tool's distance from the tablet, from 0 to 1, while not down.
    Distance { tool: ToolId, distance: f64 },
    /// A button of the tool, as a Linux input code (`BTN_STYLUS` is
    /// 0x14b).
    Button {
        tool: ToolId,
        button: u32,
        pressed: bool,
    },
    /// The end of a frame of events of `tool`, at `time_ms` on the
    /// compositor's millisecond clock.
    Frame { tool: ToolId, time_ms: u32 },
}
