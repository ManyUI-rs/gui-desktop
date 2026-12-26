// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Pen input headless: frames assembled, located over the frame on
//! screen, and well formed for the host; the reader thread wakes the
//! window for events it reads, stops when asked and ends on an error.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::task::{Context, Waker};
use std::thread;
use std::time::Duration;

use manyui_core::{Document, Widget};
use manyui_raster::PixelRect;
use wayland_client::protocol::wl_callback::{self, WlCallback};
use wayland_client::{Connection, Dispatch, QueueHandle};

use super::watch::{self, Watch};
use super::wayland::Watcher;
use super::*;
use crate::surface::{PlatformError, PresentTarget, Surface};
use crate::theme::Theme;

const PEN: ToolId = ToolId(2);
const TABLET: TabletId = TabletId(1);

/// A drawing area over logical `0..100` × `0..50`.
struct Square;

impl Locate for Square {
    fn locate(&self, x: f64, y: f64) -> Option<PenPosition> {
        ((0.0..100.0).contains(&x) && (0.0..50.0).contains(&y)).then(|| PenPosition {
            widget: "pad".into(),
            surface: (x, y),
            area: (x / 100.0, y / 50.0),
        })
    }
}

fn at(x: f64, y: f64) -> PenPosition {
    Square.locate(x, y).unwrap()
}

fn tool(event: ToolEvent) -> RawPen {
    RawPen::Tool { tool: PEN, event }
}

fn frame(time_ms: u32) -> RawPen {
    tool(ToolEvent::Frame { time_ms })
}

/// Feed `raws` and return what the host gets.
fn feed(assembler: &mut Assembler, raws: Vec<RawPen>) -> Vec<PenEvent> {
    let mut out = Vec::new();
    for raw in raws {
        assembler.feed(raw, &Square, &mut out);
    }
    out
}

fn arrive(assembler: &mut Assembler, x: f64, y: f64) -> Vec<PenEvent> {
    feed(
        assembler,
        vec![
            tool(ToolEvent::ProximityIn {
                tablet: TABLET,
                ours: true,
            }),
            tool(ToolEvent::Motion { x, y }),
            frame(1),
        ],
    )
}

#[test]
fn devices_are_reported_at_once() {
    let mut assembler = Assembler::new();
    let info = ToolInfo {
        kind: ToolKind::Pen,
        serial: Some(7),
        ..ToolInfo::default()
    };
    let out = feed(
        &mut assembler,
        vec![
            RawPen::TabletAdded {
                tablet: TABLET,
                info: TabletInfo::default(),
            },
            RawPen::ToolAdded {
                tool: PEN,
                info: info.clone(),
            },
        ],
    );
    assert_eq!(
        out,
        [
            PenEvent::TabletAdded {
                tablet: TABLET,
                info: TabletInfo::default()
            },
            PenEvent::ToolAdded { tool: PEN, info }
        ]
    );
}

#[test]
fn nothing_is_reported_before_the_frame() {
    let mut assembler = Assembler::new();
    let out = feed(
        &mut assembler,
        vec![
            tool(ToolEvent::ProximityIn {
                tablet: TABLET,
                ours: true,
            }),
            tool(ToolEvent::Motion { x: 10.0, y: 10.0 }),
            tool(ToolEvent::Down),
        ],
    );
    assert!(out.is_empty());
    let out = feed(&mut assembler, vec![frame(5)]);
    assert_eq!(
        out,
        [
            PenEvent::ProximityIn {
                tool: PEN,
                tablet: TABLET,
                at: at(10.0, 10.0)
            },
            PenEvent::TipDown {
                tool: PEN,
                at: at(10.0, 10.0)
            },
            PenEvent::Motion {
                tool: PEN,
                at: at(10.0, 10.0)
            },
            PenEvent::Frame {
                tool: PEN,
                time_ms: 5
            },
        ]
    );
}

#[test]
fn a_stroke_reports_axes_and_buttons_in_frames() {
    let mut assembler = Assembler::new();
    arrive(&mut assembler, 10.0, 10.0);
    let out = feed(
        &mut assembler,
        vec![
            tool(ToolEvent::Down),
            tool(ToolEvent::Pressure(65_535)),
            tool(ToolEvent::Tilt { x: 10.0, y: -5.0 }),
            tool(ToolEvent::Button {
                button: 0x14b,
                pressed: true,
            }),
            frame(2),
            tool(ToolEvent::Motion { x: 50.0, y: 25.0 }),
            tool(ToolEvent::Pressure(0)),
            tool(ToolEvent::Pressure(32_768)),
            frame(3),
            tool(ToolEvent::Up),
            tool(ToolEvent::Distance(65_535)),
            frame(4),
        ],
    );
    assert_eq!(
        out,
        [
            PenEvent::TipDown {
                tool: PEN,
                at: at(10.0, 10.0)
            },
            PenEvent::Pressure {
                tool: PEN,
                pressure: 1.0
            },
            PenEvent::Tilt {
                tool: PEN,
                x: 10.0,
                y: -5.0
            },
            PenEvent::Button {
                tool: PEN,
                button: 0x14b,
                pressed: true
            },
            PenEvent::Frame {
                tool: PEN,
                time_ms: 2
            },
            PenEvent::Motion {
                tool: PEN,
                at: at(50.0, 25.0)
            },
            // The frame's last value.
            PenEvent::Pressure {
                tool: PEN,
                pressure: 32_768.0 / 65_535.0
            },
            PenEvent::Frame {
                tool: PEN,
                time_ms: 3
            },
            PenEvent::Distance {
                tool: PEN,
                distance: 1.0
            },
            PenEvent::TipUp { tool: PEN },
            PenEvent::Frame {
                tool: PEN,
                time_ms: 4
            },
        ]
    );
    assert_eq!(at(50.0, 25.0).area, (0.5, 0.5));
}

#[test]
fn leaving_and_entering_the_area_close_and_open_the_stroke() {
    let mut assembler = Assembler::new();
    arrive(&mut assembler, 10.0, 10.0);
    feed(&mut assembler, vec![tool(ToolEvent::Down), frame(2)]);
    // Out of the area with the tip down.
    let out = feed(
        &mut assembler,
        vec![
            tool(ToolEvent::Motion { x: 150.0, y: 10.0 }),
            tool(ToolEvent::Pressure(100)),
            frame(3),
        ],
    );
    assert_eq!(
        out,
        [
            PenEvent::TipUp { tool: PEN },
            PenEvent::ProximityOut { tool: PEN },
            PenEvent::Frame {
                tool: PEN,
                time_ms: 3
            },
        ]
    );
    // Outside, nothing.
    let out = feed(
        &mut assembler,
        vec![tool(ToolEvent::Motion { x: 160.0, y: 10.0 }), frame(4)],
    );
    assert!(out.is_empty());
    // Back in, still down.
    let out = feed(
        &mut assembler,
        vec![tool(ToolEvent::Motion { x: 90.0, y: 10.0 }), frame(5)],
    );
    assert_eq!(
        out,
        [
            PenEvent::ProximityIn {
                tool: PEN,
                tablet: TABLET,
                at: at(90.0, 10.0)
            },
            PenEvent::TipDown {
                tool: PEN,
                at: at(90.0, 10.0)
            },
            PenEvent::Motion {
                tool: PEN,
                at: at(90.0, 10.0)
            },
            PenEvent::Frame {
                tool: PEN,
                time_ms: 5
            },
        ]
    );
    let out = feed(
        &mut assembler,
        vec![
            tool(ToolEvent::Up),
            frame(6),
            tool(ToolEvent::ProximityOut),
            frame(7),
        ],
    );
    assert_eq!(
        out,
        [
            PenEvent::TipUp { tool: PEN },
            PenEvent::Frame {
                tool: PEN,
                time_ms: 6
            },
            PenEvent::ProximityOut { tool: PEN },
            PenEvent::Frame {
                tool: PEN,
                time_ms: 7
            },
        ]
    );
}

#[test]
fn a_tap_within_one_frame_goes_down_and_up() {
    let mut assembler = Assembler::new();
    arrive(&mut assembler, 10.0, 10.0);
    let out = feed(
        &mut assembler,
        vec![tool(ToolEvent::Down), tool(ToolEvent::Up), frame(2)],
    );
    assert_eq!(
        out,
        [
            PenEvent::TipDown {
                tool: PEN,
                at: at(10.0, 10.0)
            },
            PenEvent::TipUp { tool: PEN },
            PenEvent::Frame {
                tool: PEN,
                time_ms: 2
            },
        ]
    );
}

#[test]
fn events_outside_the_area_or_another_surface_are_dropped() {
    let mut assembler = Assembler::new();
    let outside = feed(
        &mut assembler,
        vec![
            tool(ToolEvent::ProximityIn {
                tablet: TABLET,
                ours: true,
            }),
            tool(ToolEvent::Motion { x: 200.0, y: 10.0 }),
            tool(ToolEvent::Down),
            tool(ToolEvent::Button {
                button: 0x14b,
                pressed: true,
            }),
            frame(1),
            tool(ToolEvent::Up),
            frame(2),
            tool(ToolEvent::ProximityOut),
            frame(3),
        ],
    );
    assert!(outside.is_empty(), "{outside:?}");
    // Over another surface of the client, at a position inside the area.
    let elsewhere = feed(
        &mut assembler,
        vec![
            tool(ToolEvent::ProximityIn {
                tablet: TABLET,
                ours: false,
            }),
            tool(ToolEvent::Motion { x: 10.0, y: 10.0 }),
            tool(ToolEvent::Down),
            frame(4),
        ],
    );
    assert!(elsewhere.is_empty(), "{elsewhere:?}");
}

#[test]
fn a_tool_removed_while_down_ends_its_stroke_first() {
    let mut assembler = Assembler::new();
    arrive(&mut assembler, 10.0, 10.0);
    feed(&mut assembler, vec![tool(ToolEvent::Down), frame(9)]);
    let out = feed(&mut assembler, vec![RawPen::ToolRemoved { tool: PEN }]);
    assert_eq!(
        out,
        [
            PenEvent::TipUp { tool: PEN },
            PenEvent::ProximityOut { tool: PEN },
            PenEvent::Frame {
                tool: PEN,
                time_ms: 9
            },
            PenEvent::ToolRemoved { tool: PEN },
        ]
    );
}

/// Whatever the compositor sends, each tool's events stay well formed:
/// in, then down/up pairs, then out; every group closed by a frame.
#[test]
fn any_sequence_gives_well_formed_events() {
    let mut seed: u64 = 0x5eed;
    let mut next = move |bound: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % bound
    };
    for _ in 0..200 {
        let mut assembler = Assembler::new();
        let mut raws = Vec::new();
        for time in 0..60 {
            for _ in 0..=next(3) {
                let event = match next(8) {
                    0 => ToolEvent::ProximityIn {
                        tablet: TABLET,
                        ours: next(4) != 0,
                    },
                    1 => ToolEvent::ProximityOut,
                    2 => ToolEvent::Down,
                    3 => ToolEvent::Up,
                    4 => ToolEvent::Pressure(next(65_536) as u32),
                    5 => ToolEvent::Button {
                        button: 0x14b,
                        pressed: next(2) == 0,
                    },
                    _ => ToolEvent::Motion {
                        x: next(160) as f64,
                        y: next(80) as f64,
                    },
                };
                raws.push(tool(event));
            }
            raws.push(frame(time));
        }
        raws.push(RawPen::ToolRemoved { tool: PEN });
        let (mut inside, mut down, mut open) = (false, false, false);
        for event in feed(&mut assembler, raws) {
            match event {
                PenEvent::ProximityIn { at, .. } => {
                    assert!(!inside);
                    assert!((0.0..=1.0).contains(&at.area.0) && (0.0..=1.0).contains(&at.area.1));
                    inside = true;
                }
                PenEvent::ProximityOut { .. } => {
                    assert!(inside && !down);
                    inside = false;
                }
                PenEvent::TipDown { .. } => {
                    assert!(inside && !down);
                    down = true;
                }
                PenEvent::TipUp { .. } => {
                    assert!(down);
                    down = false;
                }
                PenEvent::Frame { .. } => {
                    assert!(open);
                    open = false;
                    continue;
                }
                PenEvent::ToolRemoved { .. } => {
                    assert!(!inside && !down && !open);
                    continue;
                }
                _ => assert!(inside),
            }
            open = true;
        }
    }
}

struct Source(Vec<RawPen>);

impl PenSource for Source {
    fn read(&mut self, out: &mut Vec<RawPen>) {
        out.append(&mut self.0);
    }
}

#[test]
fn pen_input_reads_its_source_and_assembles() {
    let mut input = PenInput::new(Box::new(Source(vec![
        tool(ToolEvent::ProximityIn {
            tablet: TABLET,
            ours: true,
        }),
        tool(ToolEvent::Motion { x: 1.0, y: 1.0 }),
        frame(1),
    ])));
    assert_eq!(input.pump(&Square).len(), 3);
    assert!(input.pump(&Square).is_empty());
}

/// Accepts every present.
struct Screen;

impl PresentTarget for Screen {
    fn present(
        &mut self,
        width: u32,
        height: u32,
        fill: &mut dyn FnMut(u8, &mut [u32]) -> Vec<PixelRect>,
    ) -> Result<(), PlatformError> {
        let mut buffer = vec![0; (width * height) as usize];
        fill(0, &mut buffer);
        Ok(())
    }
}

fn pad_document() -> Document {
    Document::new(
        "pen".into(),
        "Pen".into(),
        Widget::Drawing {
            id: "pad".into(),
            name: "Test area".into(),
            text: "No stroke".into(),
            strokes: Vec::new(),
        },
    )
    .unwrap()
}

#[test]
fn positions_are_located_over_the_presented_frame_only() {
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    // A HiDPI window: 2 physical pixels per logical pixel.
    surface.resize(1600, 1200, 2.0);
    surface.show(pad_document()).unwrap();
    surface.draw(&manyui_core::Labels::english()).unwrap();
    let shown = |surface: &Surface| {
        let targets = surface.shown_targets().cloned();
        targets.map(|targets| {
            let area = targets.drawings()[0].clone();
            (targets, area)
        })
    };
    // Drawn, not presented: nothing is located.
    let before = Shown {
        targets: surface.shown_targets(),
        scale: 2.0,
    };
    assert!(before.locate(400.0, 300.0).is_none());
    surface.present(&mut Screen).unwrap();
    let (targets, area) = shown(&surface).unwrap();
    let (x, y, w, h) = area.area;
    let locate = Shown {
        targets: Some(&targets),
        scale: surface.scale_factor().unwrap(),
    };
    // The centre of the area, in logical pixels.
    let (cx, cy) = (
        (f64::from(x) + f64::from(w) / 2.0) / 2.0,
        (f64::from(y) + f64::from(h) / 2.0) / 2.0,
    );
    let position = locate.locate(cx, cy).unwrap();
    assert_eq!(position.widget, "pad");
    assert_eq!(position.surface, (cx * 2.0, cy * 2.0));
    assert!((position.area.0 - 0.5).abs() < 1e-9 && (position.area.1 - 0.5).abs() < 1e-9);
    // The top-left corner is 0, 0; just outside is nothing.
    let corner = locate
        .locate(f64::from(x) / 2.0, f64::from(y) / 2.0)
        .unwrap();
    assert_eq!(corner.area, (0.0, 0.0));
    assert!(locate
        .locate(f64::from(x) / 2.0 - 1.0, f64::from(y) / 2.0)
        .is_none());
}

#[test]
fn a_document_shown_for_a_pen_frame_asks_for_a_redraw() {
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    surface.resize(800, 600, 1.0);
    surface.show(pad_document()).unwrap();
    surface.draw(&manyui_core::Labels::english()).unwrap();
    surface.present(&mut Screen).unwrap();
    assert!(!surface.needs_redraw());
    // What `Application::pen` does on a frame: the window then asks
    // winit for a redraw in the same turn of its loop.
    surface.show(pad_document()).unwrap();
    assert!(surface.needs_redraw());
}

struct Failing(Option<io::Error>);

impl PenSource for Failing {
    fn read(&mut self, _: &mut Vec<RawPen>) {}

    fn failure(&mut self) -> Option<io::Error> {
        self.0.take()
    }
}

#[test]
fn pen_input_reports_its_source_failure_once() {
    let mut input = PenInput::new(Box::new(Failing(Some(io::Error::other("lost")))));
    assert_eq!(input.failure().unwrap().to_string(), "lost");
    assert!(input.failure().is_none());
    assert!(input.pump(&Square).is_empty());
}

/// A socket whose reads give what the test sends.
struct Script {
    steps: mpsc::Receiver<io::Result<bool>>,
    reads: Arc<AtomicUsize>,
}

impl watch::Socket for Script {
    fn read(&mut self) -> io::Result<bool> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        // The test hung up: as if asked to stop.
        self.steps.recv().unwrap_or(Ok(false))
    }
}

/// A waker that tells `woken` each time it is woken.
fn counted() -> (Waker, mpsc::Receiver<()>) {
    let (sender, woken) = mpsc::channel();
    let waker = watch::waker(Box::new(move || {
        let _ = sender.send(());
    }));
    (waker, woken)
}

#[test]
fn the_reader_thread_reads_until_asked_to_stop() {
    let (steps, script) = mpsc::channel();
    let reads = Arc::new(AtomicUsize::new(0));
    let (waker, woken) = counted();
    let socket = Script {
        steps: script,
        reads: Arc::clone(&reads),
    };
    let mut thread = Watch::spawn(socket, waker).unwrap();
    steps.send(Ok(true)).unwrap();
    steps.send(Ok(true)).unwrap();
    steps.send(Ok(false)).unwrap();
    thread.join();
    assert_eq!(reads.load(Ordering::SeqCst), 3);
    assert!(thread.failure().is_none());
    // Events wake their queue's waker, never the thread's.
    assert!(woken.try_recv().is_err());
}

#[test]
fn the_reader_thread_ends_on_an_error_and_reports_it_once() {
    let (steps, script) = mpsc::channel();
    let reads = Arc::new(AtomicUsize::new(0));
    let (waker, woken) = counted();
    let socket = Script {
        steps: script,
        reads: Arc::clone(&reads),
    };
    let mut thread = Watch::spawn(socket, waker).unwrap();
    steps
        .send(Err(io::Error::other("connection lost")))
        .unwrap();
    // The window is woken to take the failure.
    woken.recv_timeout(Duration::from_secs(5)).unwrap();
    // A thread that read again would now count a second read.
    drop(steps);
    thread.join();
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    assert_eq!(thread.failure().unwrap().to_string(), "connection lost");
    assert!(thread.failure().is_none());
}

/// A compositor that answers each `wl_display.sync` at once, and nothing
/// else: `wl_callback.done`, then `wl_display.delete_id`.
fn compositor(mut stream: UnixStream) {
    let mut request = [0_u8; 12];
    while stream.read_exact(&mut request).is_ok() {
        let word = |at: usize| u32::from_ne_bytes(request[at..at + 4].try_into().unwrap());
        // Object 1 (the display), 12 bytes, opcode 0 (`sync`).
        if word(0) != 1 || word(4) != 12 << 16 {
            continue;
        }
        let callback = word(8);
        let mut answer = Vec::new();
        for value in [callback, 12 << 16, 0, 1, (12 << 16) | 1, callback] {
            answer.extend_from_slice(&value.to_ne_bytes());
        }
        if stream.write_all(&answer).is_err() {
            break;
        }
    }
}

/// A client connection and the compositor's end of it, or `None` where
/// libwayland cannot be loaded.
fn connection() -> Option<(Connection, UnixStream)> {
    let (client, server) = UnixStream::pair().unwrap();
    if let Ok(connection) = Connection::from_socket(client) {
        Some((connection, server))
    } else {
        // A CI that has libwayland sets this so that the socket-pair tests
        // cannot pass without running.
        assert!(
            std::env::var_os("MANYUI_REQUIRE_WAYLAND").is_none(),
            "libwayland-client cannot be loaded, and MANYUI_REQUIRE_WAYLAND is set"
        );
        eprintln!("skipped: libwayland-client cannot be loaded");
        None
    }
}

/// Stands for the pen's queue.
struct Probe(bool);

impl Dispatch<WlCallback, ()> for Probe {
    fn event(
        state: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            state.0 = true;
        }
    }
}

/// Drop `watcher` as the window does when it closes, and wait for its
/// thread to end.
fn stops_promptly(watcher: Watcher) {
    let (sender, stopped) = mpsc::channel();
    thread::spawn(move || {
        drop(watcher);
        let _ = sender.send(());
    });
    stopped
        .recv_timeout(Duration::from_secs(5))
        .expect("the thread stops when the window closes");
}

#[test]
fn events_read_by_the_thread_wake_the_window_at_once() {
    let Some((connection, server)) = connection() else {
        return;
    };
    thread::spawn(move || compositor(server));
    let (waker, woken) = counted();
    let mut probe = connection.new_event_queue::<Probe>();
    let mut state = Probe(false);
    // Armed, as the pen's queue is by each dispatch.
    let mut context = Context::from_waker(&waker);
    assert!(probe
        .poll_dispatch_pending(&mut context, &mut state)
        .is_pending());
    let watcher = Watcher::start(&connection, waker.clone()).unwrap();
    // An event for the probe's queue; this thread never reads the socket.
    let _ = connection.display().sync(&probe.handle(), ());
    connection.flush().unwrap();
    woken
        .recv_timeout(Duration::from_secs(5))
        .expect("the thread wakes the window");
    probe.dispatch_pending(&mut state).unwrap();
    assert!(state.0);
    // Armed again, and nothing comes: no wake, no busy loop.
    assert!(probe
        .poll_dispatch_pending(&mut context, &mut state)
        .is_pending());
    assert!(woken.recv_timeout(Duration::from_millis(200)).is_err());
    // Stopped without the compositor's help.
    stops_promptly(watcher);
}

#[test]
fn a_lost_connection_ends_the_thread_and_is_reported() {
    let Some((connection, server)) = connection() else {
        return;
    };
    let (waker, woken) = counted();
    let watcher = Watcher::start(&connection, waker).unwrap();
    // The compositor goes away.
    drop(server);
    woken
        .recv_timeout(Duration::from_secs(5))
        .expect("the failure wakes the window");
    assert!(watcher.failure().is_some());
    assert!(watcher.failure().is_none());
    stops_promptly(watcher);
}
