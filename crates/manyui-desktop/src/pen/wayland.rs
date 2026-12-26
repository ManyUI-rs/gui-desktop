// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! The Wayland glue: `tablet-v2` on `winit`'s own connection, turned into
//! [`RawPen`] values. No decision is taken here.
//!
//! The compositor sends tablet events to the client owning the surface
//! under the tool, so the protocol must be bound on the connection that
//! made the window. `winit` does not lend its connection, but its display
//! handle holds the `wl_display`: [`connect`] makes a guest
//! `wayland-backend` on it, with an event queue of its own. libwayland
//! sorts the events read from the socket into each queue, and
//! [`WaylandPen::read`] dispatches this one's without blocking.
//!
//! `winit` reads the socket, but wakes its loop only for events of its own
//! queue: when the only traffic is tablet events, it reads them and goes
//! back to sleep, and they wait for some other event. So a reader thread
//! ([`Watcher`]) blocks on the socket too, as libwayland allows several
//! threads to (`prepare_read`, `poll`, `read`): whichever thread reads,
//! the thread moves the pen's events from libwayland's queue to the pen
//! queue, which calls its waker, and the waker sends the window's event
//! loop a user event. Dispatching stays on the main thread. The waker is
//! armed by each dispatch and fires once until the next: a burst of
//! events wakes the loop once.
//!
//! The guest must not outlive `winit`'s connection: the window drops it
//! when the event loop exits (`ApplicationHandler::exiting`), which stops
//! the thread and waits for it first.

use std::collections::HashMap;
use std::io;
use std::os::unix::net::UnixStream;
use std::task::{Context, Poll, Waker};

use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use rustix::event::{PollFd, PollFlags};
use rustix::io::Errno;
use wayland_backend::client::{Backend, ObjectId, WaylandError};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_registry::WlRegistry, wl_seat::WlSeat};
use wayland_client::{
    event_created_child, Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum,
};
use wayland_protocols::wp::tablet::zv2::client::{
    zwp_tablet_manager_v2::ZwpTabletManagerV2,
    zwp_tablet_pad_group_v2::{self, ZwpTabletPadGroupV2},
    zwp_tablet_pad_ring_v2::ZwpTabletPadRingV2,
    zwp_tablet_pad_strip_v2::ZwpTabletPadStripV2,
    zwp_tablet_pad_v2::{self, ZwpTabletPadV2},
    zwp_tablet_seat_v2::{self, ZwpTabletSeatV2},
    zwp_tablet_tool_v2::{self, ZwpTabletToolV2},
    zwp_tablet_v2::{self, ZwpTabletV2},
};

use super::event::{Capabilities, TabletId, TabletInfo, ToolId, ToolInfo, ToolKind};
use super::raw::{PenSource, RawPen, ToolEvent};
use super::watch::{self, Socket, Watch};

/// `tablet-v2` bound on the window's connection.
pub(crate) struct WaylandPen {
    queue: EventQueue<State>,
    state: State,
    /// Called when events reach `queue`, armed by each dispatch.
    waker: Waker,
    /// The reader thread; `None` once stopped.
    watcher: Option<Watcher>,
    /// Why the reader thread could not start, until reported.
    failure: Option<io::Error>,
    connection: Connection,
    manager: ZwpTabletManagerV2,
    seats: Vec<ZwpTabletSeatV2>,
}

/// Bind `tablet-v2` on the connection of `display`, for events over
/// `window`, and start the reader thread, which calls `wake` (from its
/// own thread) when tablet events wait for [`PenSource::read`]. `None` on
/// X11, or when the compositor lacks the protocol or no seat: there is
/// then no pen input, and no thread.
pub(crate) fn connect(
    display: &impl HasDisplayHandle,
    window: &impl HasWindowHandle,
    wake: Box<dyn Fn() + Send + Sync>,
) -> Option<WaylandPen> {
    let RawDisplayHandle::Wayland(display) = display.display_handle().ok()?.as_raw() else {
        return None;
    };
    let RawWindowHandle::Wayland(window) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: the pointer is winit's live `wl_display`, from its display
    // handle; winit's connection (and libwayland, loaded once for the
    // process by wayland-sys) stays open until its event loop has exited,
    // and the window drops this guest in `exiting`, before that. The guest
    // does not close the display when dropped.
    #[allow(unsafe_code)]
    let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
    let connection = Connection::from_backend(backend);
    let (globals, mut queue) = registry_queue_init::<State>(&connection).ok()?;
    let qh = queue.handle();
    // Version 1: no dial, no bus type, which the host is not told.
    let manager: ZwpTabletManagerV2 = globals.bind(&qh, 1..=1, ()).ok()?;
    let seat_names: Vec<u32> = globals.contents().with_list(|list| {
        list.iter()
            .filter(|global| global.interface == WlSeat::interface().name)
            .map(|global| global.name)
            .collect()
    });
    let seats: Vec<ZwpTabletSeatV2> = seat_names
        .into_iter()
        .map(|name| {
            let seat: WlSeat = globals.registry().bind(name, 1, &qh, ());
            manager.get_tablet_seat(&seat, &qh, ())
        })
        .collect();
    if seats.is_empty() {
        manager.destroy();
        let _ = connection.flush();
        return None;
    }
    let mut state = State {
        surface: window.surface.as_ptr() as usize,
        next: 0,
        tablets: HashMap::new(),
        tools: HashMap::new(),
        events: Vec::new(),
    };
    // The tablets and tools already there.
    queue.roundtrip(&mut state).ok()?;
    let waker = watch::waker(wake);
    let (watcher, failure) = match Watcher::start(&connection, waker.clone()) {
        Ok(watcher) => (Some(watcher), None),
        // Pen events then wait for winit's next wake-up, as before.
        Err(error) => (None, Some(error)),
    };
    let mut pen = WaylandPen {
        queue,
        state,
        waker,
        watcher,
        failure,
        connection,
        manager,
        seats,
    };
    // Armed before any tablet event is read; the events of the
    // roundtrip wait in `state` for the first read.
    pen.dispatch();
    Some(pen)
}

impl WaylandPen {
    /// Dispatch the events in the queue, then arm the waker for the next
    /// ones. A failure means the connection is lost, which winit reports
    /// itself, and the reader thread too.
    fn dispatch(&mut self) {
        let mut context = Context::from_waker(&self.waker);
        match self
            .queue
            .poll_dispatch_pending(&mut context, &mut self.state)
        {
            Poll::Ready(Ok(never)) => match never {},
            Poll::Ready(Err(_)) | Poll::Pending => {}
        }
    }
}

impl PenSource for WaylandPen {
    fn read(&mut self, out: &mut Vec<RawPen>) {
        self.dispatch();
        out.append(&mut self.state.events);
    }

    fn failure(&mut self) -> Option<io::Error> {
        self.failure
            .take()
            .or_else(|| self.watcher.as_ref()?.failure())
    }
}

impl Drop for WaylandPen {
    fn drop(&mut self) {
        // The thread reads the connection: it ends first.
        self.watcher = None;
        for (_, tool) in self.state.tools.drain() {
            tool.proxy.destroy();
        }
        for (_, tablet) in self.state.tablets.drain() {
            tablet.proxy.destroy();
        }
        for seat in &self.seats {
            seat.destroy();
        }
        self.manager.destroy();
        let _ = self.connection.flush();
    }
}

/// The reader thread on a connection, and how to stop it.
pub(crate) struct Watcher {
    watch: Watch,
    /// Closed to stop the thread: its end then reads end of file.
    stop: Option<UnixStream>,
}

impl Watcher {
    /// Start reading `connection` on a thread. `waker` is woken if the
    /// thread ends on an error; the queues it fills wake their own.
    ///
    /// # Errors
    ///
    /// The thread cannot be started.
    pub(crate) fn start(connection: &Connection, waker: Waker) -> io::Result<Self> {
        let (stop, stopped) = UnixStream::pair()?;
        let reader = Reader {
            connection: connection.clone(),
            stop: stopped,
        };
        Ok(Self {
            watch: Watch::spawn(reader, waker)?,
            stop: Some(stop),
        })
    }

    /// The error the thread ended on, given once.
    pub(crate) fn failure(&self) -> Option<io::Error> {
        self.watch.failure()
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop = None;
        self.watch.join();
    }
}

/// The reader thread's side of the connection.
struct Reader {
    connection: Connection,
    stop: UnixStream,
}

impl Socket for Reader {
    fn read(&mut self) -> io::Result<bool> {
        let Some(guard) = self.connection.prepare_read() else {
            // Another thread read events that wait in libwayland's queue
            // for this connection: moved to their queues, they wake them.
            self.connection
                .backend()
                .dispatch_inner_queue()
                .map_err(into_io)?;
            return Ok(true);
        };
        // The read is prepared before polling, as libwayland requires of
        // every reading thread; dropping the guard cancels it.
        let stopped = {
            let mut fds = [
                PollFd::from_borrowed_fd(guard.connection_fd(), PollFlags::IN | PollFlags::ERR),
                PollFd::new(&self.stop, PollFlags::IN),
            ];
            loop {
                match rustix::event::poll(&mut fds, None) {
                    Ok(_) => break,
                    Err(Errno::INTR) => {}
                    Err(error) => return Err(error.into()),
                }
            }
            !fds[1].revents().is_empty()
        };
        if stopped {
            return Ok(false);
        }
        // Whichever thread reads, libwayland sorts the events into each
        // queue's, and the read moves this connection's to their queues.
        match guard.read() {
            Ok(_) => Ok(true),
            // Nothing to read after all.
            Err(WaylandError::Io(error)) if error.kind() == io::ErrorKind::WouldBlock => Ok(true),
            Err(error) => Err(into_io(error)),
        }
    }
}

fn into_io(error: WaylandError) -> io::Error {
    match error {
        WaylandError::Io(error) => error,
        error => io::Error::other(error.to_string()),
    }
}

struct Tablet {
    id: TabletId,
    info: TabletInfo,
    proxy: ZwpTabletV2,
}

struct Tool {
    id: ToolId,
    info: ToolInfo,
    proxy: ZwpTabletToolV2,
}

struct State {
    /// The window's `wl_surface`, as an address: only compared.
    surface: usize,
    next: u32,
    tablets: HashMap<ObjectId, Tablet>,
    tools: HashMap<ObjectId, Tool>,
    events: Vec<RawPen>,
}

impl State {
    fn number(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    fn tool_event(&mut self, tool: &ZwpTabletToolV2, event: ToolEvent) {
        if let Some(known) = self.tools.get(&tool.id()) {
            self.events.push(RawPen::Tool {
                tool: known.id,
                event,
            });
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // A seat or tablet manager added later is not bound.
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: <WlSeat as Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpTabletManagerV2, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwpTabletManagerV2,
        _: <ZwpTabletManagerV2 as Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpTabletSeatV2, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwpTabletSeatV2,
        event: zwp_tablet_seat_v2::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_tablet_seat_v2::Event::TabletAdded { id } => {
                let tablet = Tablet {
                    id: TabletId(state.number()),
                    info: TabletInfo::default(),
                    proxy: id,
                };
                state.tablets.insert(tablet.proxy.id(), tablet);
            }
            zwp_tablet_seat_v2::Event::ToolAdded { id } => {
                let tool = Tool {
                    id: ToolId(state.number()),
                    info: ToolInfo::default(),
                    proxy: id,
                };
                state.tools.insert(tool.proxy.id(), tool);
            }
            // Pads (buttons, rings, strips) are not reported.
            _ => {}
        }
    }

    event_created_child!(State, ZwpTabletSeatV2, [
        zwp_tablet_seat_v2::EVT_TABLET_ADDED_OPCODE => (ZwpTabletV2, ()),
        zwp_tablet_seat_v2::EVT_TOOL_ADDED_OPCODE => (ZwpTabletToolV2, ()),
        zwp_tablet_seat_v2::EVT_PAD_ADDED_OPCODE => (ZwpTabletPadV2, ()),
    ]);
}

impl Dispatch<ZwpTabletV2, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &ZwpTabletV2,
        event: zwp_tablet_v2::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let key = proxy.id();
        match event {
            zwp_tablet_v2::Event::Removed => {
                if let Some(tablet) = state.tablets.remove(&key) {
                    tablet.proxy.destroy();
                    state
                        .events
                        .push(RawPen::TabletRemoved { tablet: tablet.id });
                }
            }
            zwp_tablet_v2::Event::Done => {
                if let Some(tablet) = state.tablets.get(&key) {
                    state.events.push(RawPen::TabletAdded {
                        tablet: tablet.id,
                        info: tablet.info.clone(),
                    });
                }
            }
            event => {
                if let Some(tablet) = state.tablets.get_mut(&key) {
                    describe_tablet(&mut tablet.info, event);
                }
            }
        }
    }
}

fn describe_tablet(info: &mut TabletInfo, event: zwp_tablet_v2::Event) {
    match event {
        zwp_tablet_v2::Event::Name { name } => info.name = Some(name),
        zwp_tablet_v2::Event::Id { vid, pid } => info.usb_id = Some((vid, pid)),
        zwp_tablet_v2::Event::Path { path } => info.paths.push(path),
        _ => {}
    }
}

impl Dispatch<ZwpTabletToolV2, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &ZwpTabletToolV2,
        event: zwp_tablet_tool_v2::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwp_tablet_tool_v2::Event as E;
        let key = proxy.id();
        let event = match event {
            E::Removed => {
                if let Some(tool) = state.tools.remove(&key) {
                    tool.proxy.destroy();
                    state.events.push(RawPen::ToolRemoved { tool: tool.id });
                }
                return;
            }
            E::Done => {
                if let Some(tool) = state.tools.get(&key) {
                    state.events.push(RawPen::ToolAdded {
                        tool: tool.id,
                        info: tool.info.clone(),
                    });
                }
                return;
            }
            E::ProximityIn {
                tablet, surface, ..
            } => {
                let Some(tablet) = state.tablets.get(&tablet.id()) else {
                    return;
                };
                ToolEvent::ProximityIn {
                    tablet: tablet.id,
                    ours: surface.id().as_ptr() as usize == state.surface,
                }
            }
            E::ProximityOut => ToolEvent::ProximityOut,
            E::Down { .. } => ToolEvent::Down,
            E::Up => ToolEvent::Up,
            E::Motion { x, y } => ToolEvent::Motion { x, y },
            E::Pressure { pressure } => ToolEvent::Pressure(pressure),
            E::Distance { distance } => ToolEvent::Distance(distance),
            E::Tilt { tilt_x, tilt_y } => ToolEvent::Tilt {
                x: tilt_x,
                y: tilt_y,
            },
            E::Button {
                button,
                state: pressed,
                ..
            } => ToolEvent::Button {
                button,
                pressed: matches!(
                    pressed,
                    WEnum::Value(zwp_tablet_tool_v2::ButtonState::Pressed)
                ),
            },
            E::Frame { time } => ToolEvent::Frame { time_ms: time },
            event => {
                if let Some(tool) = state.tools.get_mut(&key) {
                    describe_tool(&mut tool.info, event);
                }
                return;
            }
        };
        state.tool_event(proxy, event);
    }
}

fn describe_tool(info: &mut ToolInfo, event: zwp_tablet_tool_v2::Event) {
    use zwp_tablet_tool_v2::{Capability, Event as E, Type};
    let joined = |hi: u32, lo: u32| (u64::from(hi) << 32) | u64::from(lo);
    match event {
        E::Type {
            tool_type: WEnum::Value(kind),
        } => {
            info.kind = match kind {
                Type::Pen => ToolKind::Pen,
                Type::Eraser => ToolKind::Eraser,
                Type::Brush => ToolKind::Brush,
                Type::Pencil => ToolKind::Pencil,
                Type::Airbrush => ToolKind::Airbrush,
                Type::Finger => ToolKind::Finger,
                Type::Mouse => ToolKind::Mouse,
                Type::Lens => ToolKind::Lens,
                _ => ToolKind::Unknown,
            };
        }
        E::HardwareSerial {
            hardware_serial_hi,
            hardware_serial_lo,
        } => info.serial = Some(joined(hardware_serial_hi, hardware_serial_lo)),
        E::HardwareIdWacom {
            hardware_id_hi,
            hardware_id_lo,
        } => info.wacom_id = Some(joined(hardware_id_hi, hardware_id_lo)),
        E::Capability {
            capability: WEnum::Value(capability),
        } => {
            let c: &mut Capabilities = &mut info.capabilities;
            match capability {
                Capability::Tilt => c.tilt = true,
                Capability::Pressure => c.pressure = true,
                Capability::Distance => c.distance = true,
                Capability::Rotation => c.rotation = true,
                Capability::Slider => c.slider = true,
                Capability::Wheel => c.wheel = true,
                _ => {}
            }
        }
        _ => {}
    }
}

impl Dispatch<ZwpTabletPadV2, ()> for State {
    fn event(
        _: &mut Self,
        proxy: &ZwpTabletPadV2,
        event: zwp_tablet_pad_v2::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_tablet_pad_v2::Event::Removed = event {
            proxy.destroy();
        }
    }

    event_created_child!(State, ZwpTabletPadV2, [
        zwp_tablet_pad_v2::EVT_GROUP_OPCODE => (ZwpTabletPadGroupV2, ()),
    ]);
}

impl Dispatch<ZwpTabletPadGroupV2, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwpTabletPadGroupV2,
        _: zwp_tablet_pad_group_v2::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }

    event_created_child!(State, ZwpTabletPadGroupV2, [
        zwp_tablet_pad_group_v2::EVT_RING_OPCODE => (ZwpTabletPadRingV2, ()),
        zwp_tablet_pad_group_v2::EVT_STRIP_OPCODE => (ZwpTabletPadStripV2, ()),
    ]);
}

impl Dispatch<ZwpTabletPadRingV2, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwpTabletPadRingV2,
        _: <ZwpTabletPadRingV2 as Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpTabletPadStripV2, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwpTabletPadStripV2,
        _: <ZwpTabletPadStripV2 as Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
