// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! The window: `winit` events in, `softbuffer` buffers out. Thin glue
//! around [`Surface`], which holds every decision.
//!
//! The window opens on Wayland or X11, whichever `winit` finds, and on
//! macOS and Windows, which are built but not qualified yet (MUI-060
//! PF-03). It presents the canvas with `softbuffer`, copying only the
//! damage ([`softbuffer::Buffer::present_with_damage`]) where the platform
//! keeps buffers (Wayland, X11, Windows); on macOS every buffer is new,
//! so every present copies the whole canvas. The compositor draws the
//! mouse cursor: the renderer's own sprite is never used. No desktop
//! setting is read: the application supplies the theme.
//!
//! The window is exposed to assistive technology with `accesskit_winit`
//! (AT-SPI on Linux, NSAccessibility on macOS, UI Automation on Windows):
//! the adapter is created before the window is shown, the tree of each
//! presented frame is given after its present, with the frame's focus as
//! AccessKit's focus, and the actions asked come back through the event
//! loop to [`Surface::access_action`]. On a new screen marked with an
//! initial focus (MUI-075), that first tree's focus is the zone's node,
//! the focused row within a tree or table, said as any focus on a new
//! screen is, with no live region (IF-27).
//!
//! Text entries (MUI-048 §5): the text a key types comes from the keyboard
//! layout, which xkb gives `winit` on Wayland and X11 (`KeyEvent::text`,
//! dead keys and compose already committed), and AppKit on macOS, Option
//! included (MUI-060 PF-06), and an input method's
//! committed text from `Ime::Commit`. An input method is allowed only
//! while an entry or a text area has the focus (`Window::set_ime_allowed`),
//! its purpose normal (an entry is never a secret), and its candidates are
//! put by the caret of the entry or text area (MUI-059 TA-53), as the
//! frame on screen drew it (`Window::set_ime_cursor_area`). A key and a commit are
//! never both given for one key press: `winit`'s X11 backend gives an
//! XIM's text either as a key event or, while it composes, as a commit,
//! and on Wayland a key the input method passes on is a key event only.
//! While it composes, keys are dropped and only the committed text is an
//! edit.

use std::num::NonZeroU32;
use std::rc::Rc;
#[cfg(target_os = "linux")]
use std::sync::Mutex;
use std::time::{Duration, Instant};

use manyui_core::{Labels, StandardCommand};
use manyui_raster::{MissingGlyphs, PixelRect};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::window::{ImePurpose, Window, WindowId};

use crate::access::{AccessBridge, AccessLabels};
use crate::keys::{decode, decode_command, decode_text, KeyEvent, Platform};
use crate::pen::PenEvent;
#[cfg(target_os = "linux")]
use crate::pen::{PenInput, PenOutput, Shown as ShownAreas};
use crate::pointer::Pointer;
use crate::surface::{
    DrawError, Input, PlatformError, PresentError, PresentTarget, Presented, Surface,
};
use crate::theme::Theme;

/// Consecutive failed presents after which the window gives up.
const MAX_PRESENT_FAILURES: u32 = 3;

/// Whether the application goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// Keep the window.
    Continue,
    /// Close the window and return from [`run`].
    Quit,
}

/// The application behind a window. Every method gets the surface to show
/// documents on ([`Surface::show`]) and to change the theme.
pub trait Application {
    /// The labels the renderer draws with (OK, Back, marks).
    fn labels(&self) -> Labels<'_>;

    /// The window is open: show the first document.
    fn start(&mut self, surface: &mut Surface) -> Control;

    /// A key, click or wheel event gave something other than
    /// [`Input::Ignored`].
    fn input(&mut self, surface: &mut Surface, input: Input) -> Control;

    /// The renderer refused the document ([`DrawError::Refused`]): the
    /// window shows its background. The application may show another
    /// document, such as a message; by default it does nothing.
    fn draw_failed(&mut self, surface: &mut Surface, error: DrawError) -> Control {
        let _ = (surface, error);
        Control::Continue
    }

    /// The words added for assistive technology to a tree row's
    /// description (its state and level), in the application's language.
    fn access_labels(&self) -> AccessLabels {
        AccessLabels::english()
    }

    /// How often [`Application::poll`] is called, if ever: for work done
    /// meanwhile, such as a scan.
    fn poll_interval(&self) -> Option<Duration> {
        None
    }

    /// Called every [`Application::poll_interval`].
    fn poll(&mut self, surface: &mut Surface) -> Control {
        let _ = surface;
        Control::Continue
    }

    /// A pen event over a drawing area of the frame on screen (MUI-055):
    /// input, never an intent. The host may add to its strokes and show
    /// the document again. By default nothing happens. Outside every
    /// drawing area the pen is the pointer: its taps reach
    /// [`Application::input`] as the mouse's clicks do.
    fn pen(&mut self, surface: &mut Surface, event: PenEvent) -> Control {
        let _ = (surface, event);
        Control::Continue
    }
}

/// How the window opens.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowOptions {
    /// The window's title (public text).
    pub title: String,
    /// The first size, in logical pixels.
    pub size: (u32, u32),
    /// The first theme.
    pub theme: Theme,
    /// The product shown in the header, if any (public text).
    pub product: Option<String>,
    /// What the window draws for a character none of the embedded fonts
    /// can draw, chosen by the host (see [`Surface::new`]).
    pub missing_glyphs: MissingGlyphs,
    /// The drawing areas whose strokes the renderer keeps the pixels of
    /// (MUI-055, [`Surface::set_stroke_cache`]): 0, the default, for none;
    /// at most [`manyui_raster::MAX_STROKE_CACHE_AREAS`]. For an
    /// application that shows a new document on each pen event.
    pub stroke_cache: usize,
}

impl WindowOptions {
    /// Options with `missing_glyphs`, the host's explicit choice, never a
    /// default: [`MissingGlyphs::Replace`] for most screens,
    /// [`MissingGlyphs::Refuse`] where a replaced character could mislead,
    /// such as a destructive confirmation. The rest: the title `ManyUI`,
    /// 1024 × 768 logical pixels, the default theme, no product and no
    /// stroke cache.
    #[must_use]
    pub fn new(missing_glyphs: MissingGlyphs) -> Self {
        Self {
            title: "ManyUI".into(),
            size: (1024, 768),
            theme: Theme::default(),
            product: None,
            missing_glyphs,
            stroke_cache: 0,
        }
    }
}

/// Why the window could not run. Never contains document text.
#[non_exhaustive]
#[derive(Debug)]
pub enum RunError {
    /// The embedded font cannot be read.
    Font,
    /// No event loop: no Wayland or X11 display on Linux, or one already
    /// ran.
    EventLoop(winit::error::EventLoopError),
    /// The window could not be created.
    Window(winit::error::OsError),
    /// `softbuffer` could not use the window.
    Buffer(softbuffer::SoftBufferError),
    /// Presenting failed repeatedly.
    Present,
    /// The pen's reader thread stopped on this error: pen events waited
    /// for other events from then on. The window stayed open. Linux only:
    /// there is no pen input on macOS or Windows (MUI-060 PF-10).
    Pen(std::io::Error),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Font => f.write_str("the embedded font cannot be read"),
            Self::EventLoop(error) => write!(f, "no event loop: {error}"),
            Self::Window(error) => write!(f, "cannot create the window: {error}"),
            Self::Buffer(error) => write!(f, "cannot present to the window: {error}"),
            Self::Present => f.write_str("presenting to the window failed repeatedly"),
            Self::Pen(error) => write!(f, "pen input stopped waking the window: {error}"),
        }
    }
}

impl std::error::Error for RunError {}

/// Open a window and run `app` in it until it quits or the window is
/// closed. Must be called on the main thread (on macOS, `winit` panics
/// otherwise).
///
/// On macOS, Cmd+Q is the application menu's Quit, which `winit` adds:
/// AppKit ends the process there and then, so this function does not
/// return and the application is not asked.
///
/// # Errors
///
/// See [`RunError`].
pub fn run(options: WindowOptions, app: impl Application) -> Result<(), RunError> {
    let mut surface =
        Surface::new(options.theme, options.missing_glyphs).map_err(|_| RunError::Font)?;
    surface.set_product(options.product.clone());
    surface.set_stroke_cache(options.stroke_cache);
    // Opened on the first copy only.
    #[cfg(feature = "clipboard")]
    surface.set_clipboard(Some(Box::new(crate::clipboard::SystemClipboard::new())));
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(RunError::EventLoop)?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut handler = Handler {
        app,
        bridge: AccessBridge::new(&options.title),
        proxy: event_loop.create_proxy(),
        options,
        surface,
        window: None,
        started: false,
        modifiers: ModifiersState::empty(),
        clock: Instant::now(),
        next_poll: None,
        failures: 0,
        error: None,
        #[cfg(target_os = "linux")]
        pen: None,
        ime_allowed: false,
        ime_area: None,
    };
    event_loop
        .run_app(&mut handler)
        .map_err(RunError::EventLoop)?;
    handler.error.map_or(Ok(()), Err)
}

/// What other threads wake the event loop for.
#[derive(Debug)]
enum UserEvent {
    /// AccessKit's requests.
    Access(accesskit_winit::Event),
    /// Tablet events wait in the pen's queue: winit read them, or the
    /// pen's reader thread did, and winit does not wake for them.
    #[cfg(target_os = "linux")]
    Pen,
}

impl From<accesskit_winit::Event> for UserEvent {
    fn from(event: accesskit_winit::Event) -> Self {
        Self::Access(event)
    }
}

/// A window, its `softbuffer` surface and its AccessKit adapter.
struct Shown {
    window: Rc<Window>,
    adapter: accesskit_winit::Adapter,
    // Kept for as long as the surface.
    _context: softbuffer::Context<Rc<Window>>,
    buffers: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    size: (u32, u32),
}

impl PresentTarget for Shown {
    fn present(
        &mut self,
        width: u32,
        height: u32,
        fill: &mut dyn FnMut(u8, &mut [u32]) -> Vec<PixelRect>,
    ) -> Result<(), PlatformError> {
        let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return Err(PlatformError);
        };
        if self.size != (width, height) {
            self.buffers.resize(w, h).map_err(|_| PlatformError)?;
            self.size = (width, height);
        }
        let mut buffer = self.buffers.buffer_mut().map_err(|_| PlatformError)?;
        let age = buffer.age();
        let rects = fill(age, &mut buffer);
        let damage: Vec<softbuffer::Rect> = rects
            .iter()
            .filter_map(|rect| {
                Some(softbuffer::Rect {
                    x: rect.x,
                    y: rect.y,
                    width: NonZeroU32::new(rect.width)?,
                    height: NonZeroU32::new(rect.height)?,
                })
            })
            .collect();
        if damage.is_empty() {
            buffer.present()
        } else {
            buffer.present_with_damage(&damage)
        }
        .map_err(|_| PlatformError)
    }
}

struct Handler<A> {
    app: A,
    bridge: AccessBridge,
    proxy: EventLoopProxy<UserEvent>,
    options: WindowOptions,
    surface: Surface,
    window: Option<Shown>,
    started: bool,
    modifiers: ModifiersState,
    clock: Instant,
    next_poll: Option<Instant>,
    failures: u32,
    error: Option<RunError>,
    /// Tablet input, on Wayland when the compositor offers it. Dropped
    /// before winit's connection closes.
    #[cfg(target_os = "linux")]
    pen: Option<PenInput>,
    /// An input method is allowed: a text entry has the focus.
    ime_allowed: bool,
    /// Where the input method was last told the focused entry's caret is.
    ime_area: Option<PixelRect>,
}

impl<A: Application> Handler<A> {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<(), RunError> {
        let (width, height) = self.options.size;
        let attributes = Window::default_attributes()
            .with_title(self.options.title.clone())
            .with_inner_size(LogicalSize::new(f64::from(width), f64::from(height)))
            // Shown once the AccessKit adapter exists, as it requires.
            .with_visible(false);
        let window = Rc::new(
            event_loop
                .create_window(attributes)
                .map_err(RunError::Window)?,
        );
        let adapter = accesskit_winit::Adapter::with_event_loop_proxy(
            event_loop,
            &window,
            self.proxy.clone(),
        );
        let context = softbuffer::Context::new(window.clone()).map_err(RunError::Buffer)?;
        let buffers =
            softbuffer::Surface::new(&context, window.clone()).map_err(RunError::Buffer)?;
        let size = window.inner_size();
        self.surface
            .resize(size.width, size.height, window.scale_factor());
        window.set_visible(true);
        #[cfg(target_os = "linux")]
        self.connect_pen(event_loop, &window);
        self.window = Some(Shown {
            window,
            adapter,
            _context: context,
            buffers,
            size: (0, 0),
        });
        Ok(())
    }

    /// Bind the compositor's tablet protocol on winit's Wayland connection,
    /// if it is one and offers it (MUI-055).
    #[cfg(target_os = "linux")]
    fn connect_pen(&mut self, event_loop: &ActiveEventLoop, window: &Window) {
        // Called by the pen's reader thread; a lock, so that the call is
        // Sync whatever the platform's proxy.
        let proxy = Mutex::new(self.proxy.clone());
        let wake = move || {
            if let Ok(proxy) = proxy.lock() {
                // Fails only once the event loop is gone.
                let _ = proxy.send_event(UserEvent::Pen);
            }
        };
        self.pen = crate::pen::wayland::connect(event_loop, window, Box::new(wake))
            .map(|source| PenInput::new(Box::new(source)));
    }

    /// Carry out what the application asked, then ask for a frame if the
    /// surface changed.
    fn after(&mut self, event_loop: &ActiveEventLoop, control: Control) {
        if control == Control::Quit {
            event_loop.exit();
            return;
        }
        self.sync_ime();
        if self.surface.needs_redraw() {
            if let Some(shown) = &self.window {
                shown.window.request_redraw();
            }
        }
    }

    /// Allow an input method only while a text entry or area has the focus
    /// (MUI-048 §5, MUI-059 TA-53): it never takes the keys of a list or a
    /// shortcut, nor a key typed while a masked field is on screen
    /// (MUI-047). Its candidates go by the caret of the entry or area, as
    /// the frame on screen drew it; when it draws none (out of view), the
    /// input method keeps the place it was last given.
    fn sync_ime(&mut self) {
        let Some(shown) = &self.window else {
            return;
        };
        let allowed = self.surface.focused_entry().is_some();
        if allowed != self.ime_allowed {
            if allowed {
                // A text entry's value is public, never a secret (MUI-048
                // §2): no password purpose.
                shown.window.set_ime_purpose(ImePurpose::Normal);
            }
            shown.window.set_ime_allowed(allowed);
            self.ime_allowed = allowed;
            self.ime_area = None;
        }
        let area = if allowed {
            self.surface.focused_entry_rect()
        } else {
            None
        };
        if area != self.ime_area {
            if let Some(rect) = area {
                let position = PhysicalPosition::new(rect.x, rect.y);
                let size = PhysicalSize::new(rect.width, rect.height);
                shown.window.set_ime_cursor_area(position, size);
            }
            self.ime_area = area;
        }
    }

    fn input(&mut self, event_loop: &ActiveEventLoop, input: Input) {
        let control = self.answer(input);
        self.after(event_loop, control);
    }

    /// The application's answer to `input`; it is not asked about
    /// [`Input::Ignored`].
    fn answer(&mut self, input: Input) -> Control {
        match input {
            Input::Ignored => Control::Continue,
            input => self.app.input(&mut self.surface, input),
        }
    }

    /// A pointer event, the mouse's or a pen's outside every drawing area
    /// (MUI-055): the same hover, the same targets of the frame on screen
    /// and the same gate for both. The application's answer.
    fn pointer(&mut self, event: Pointer) -> Control {
        let now = self.now_ms();
        let input = event.apply(&mut self.surface, now);
        self.answer(input)
    }

    fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        let mut control = Control::Continue;
        match self.surface.draw(&self.app.labels()) {
            Ok(()) | Err(DrawError::NoDocument | DrawError::NoCanvas) => {}
            Err(error) => control = self.app.draw_failed(&mut self.surface, error),
        }
        let mut queued = Input::Ignored;
        if let Some(shown) = &mut self.window {
            let presented = self.surface.present(shown);
            match presented {
                Err(PresentError::Platform) => {
                    self.failures += 1;
                    if self.failures >= MAX_PRESENT_FAILURES {
                        self.error = Some(RunError::Present);
                        event_loop.exit();
                        return;
                    }
                }
                _ => self.failures = 0,
            }
            if !matches!(presented, Ok(Presented::Again)) {
                // The tree of the frame now on screen, or the window alone.
                self.publish();
            }
            if presented == Ok(Presented::Frame) {
                // After every frame presented, whether a key is held or
                // not: a key held while edits were in flight, now
                // answered, or the select of the row a need reached
                // (MUI-026, MUI-027); then an action of assistive
                // technology.
                queued = self.surface.release_held();
                if queued == Input::Ignored {
                    queued = self.surface.run_queued();
                }
            }
        }
        if control == Control::Continue && queued != Input::Ignored {
            self.input(event_loop, queued);
        } else {
            self.after(event_loop, control);
        }
    }

    /// Give assistive technology the tree of the frame on screen.
    fn publish(&mut self) {
        let Some(shown) = &mut self.window else {
            return;
        };
        let bridge = &mut self.bridge;
        bridge.set_labels(self.app.access_labels());
        let tree = self.surface.accessibility();
        let instruments = self.surface.instruments();
        let locale = self.surface.locale();
        let commands = self.surface.commands();
        shown
            .adapter
            .update_if_active(|| bridge.update_with_commands(tree, instruments, locale, commands));
    }

    /// Give the application the pen events received, located over the
    /// frame on screen, and the surface the pointer's, as the mouse's, in
    /// the order the tablet sent them. A document the application shows
    /// is drawn in the same turn of the event loop when called for the
    /// reader thread's user event: winit delivers redraws after user
    /// events.
    #[cfg(target_os = "linux")]
    fn pump_pen(&mut self, event_loop: &ActiveEventLoop) {
        let Some(pen) = &mut self.pen else {
            return;
        };
        if let Some(error) = pen.failure() {
            // Pen events still come, though late: `run` reports it.
            if self.error.is_none() {
                self.error = Some(RunError::Pen(error));
            }
        }
        let outputs = pen.pump(&ShownAreas {
            targets: self.surface.shown_targets(),
            scale: self.surface.scale_factor().unwrap_or(1.0),
        });
        if outputs.is_empty() {
            return;
        }
        let mut control = Control::Continue;
        for output in outputs {
            control = match output {
                PenOutput::Pen(event) => self.app.pen(&mut self.surface, event),
                PenOutput::Pointer(event) => self.pointer(event),
            };
            if control == Control::Quit {
                break;
            }
        }
        self.after(event_loop, control);
    }

    /// What AccessKit asks: the first tree, or an action of assistive
    /// technology, through the same gate as keys and clicks.
    fn access(&mut self, event_loop: &ActiveEventLoop, event: accesskit_winit::Event) {
        match event.window_event {
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                // The whole tree, text areas' unchanged runs included.
                self.bridge.forget_sent();
                self.publish();
            }
            accesskit_winit::WindowEvent::ActionRequested(request) => {
                let input = match self.bridge.request(&request) {
                    Some((key, action)) => {
                        let key = key.to_owned();
                        self.surface.access_action(&key, action)
                    }
                    None => Input::Ignored,
                };
                self.input(event_loop, input);
            }
            accesskit_winit::WindowEvent::AccessibilityDeactivated => self.bridge.forget_sent(),
        }
    }

    fn now_ms(&self) -> u64 {
        u64::try_from(self.clock.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

impl<A: Application> ApplicationHandler<UserEvent> for Handler<A> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            if let Err(error) = self.open(event_loop) {
                self.error = Some(error);
                event_loop.exit();
                return;
            }
        }
        let control = if self.started {
            Control::Continue
        } else {
            self.started = true;
            self.app.start(&mut self.surface)
        };
        self.surface.request_redraw();
        self.after(event_loop, control);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some(shown) = &mut self.window {
            shown.adapter.process_event(&shown.window, &event);
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                let factor = self
                    .window
                    .as_ref()
                    .map_or(1.0, |shown| shown.window.scale_factor());
                self.surface.resize(size.width, size.height, factor);
                self.after(event_loop, Control::Continue);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(shown) = &self.window {
                    let size = shown.window.inner_size();
                    self.surface.resize(size.width, size.height, scale_factor);
                }
                self.after(event_loop, Control::Continue);
            }
            WindowEvent::RedrawRequested => self.redraw(event_loop),
            WindowEvent::Focused(_) => {
                // Keyboard focus changed: keys wait for a new frame.
                self.surface.invalidate();
                self.after(event_loop, Control::Continue);
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            // TODO(MUI-048 §4 "Input methods", §5 "Desktop"): draw the
            // text being composed at the caret, underlined, with its
            // cursor converted from bytes to scalar values, once
            // manyui-raster takes it as a draw-time parameter; 95d1919
            // does not ("not drawn in this version"). Until then only the
            // input method's own window shows it, and it never reaches
            // the document or an intent.
            WindowEvent::Ime(ime) => match ime {
                Ime::Preedit(text, _) => self.surface.set_composing(!text.is_empty()),
                Ime::Commit(text) => {
                    let input = self.surface.commit(&text);
                    self.input(event_loop, input);
                }
                Ime::Enabled | Ime::Disabled => self.surface.set_composing(false),
            },
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                let platform = self.surface.platform();
                let command = decode_command(
                    &event.key_without_modifiers(),
                    event.physical_key,
                    self.modifiers,
                    platform,
                );
                let input = self.surface.key(KeyEvent {
                    key: decode(&event.logical_key, self.modifiers, platform),
                    command,
                    text: decode_text(event.text.as_deref(), self.modifiers, platform),
                    pressed: event.state == ElementState::Pressed,
                    repeat: event.repeat,
                    synthetic: is_synthetic,
                });
                self.input(event_loop, input);
            }
            // Hover only, the application not asked, but while a splitter
            // is dragged (MUI-070 LR-26): it moves, and is drawn again.
            WindowEvent::CursorMoved { position, .. } => {
                let control = self.pointer(Pointer::Moved {
                    x: position.x,
                    y: position.y,
                });
                self.after(event_loop, control);
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer(Pointer::Left);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } if self.surface.platform() == Platform::Mac && self.modifiers.control_key() => {
                // Ctrl+click is the secondary click on macOS (MUI-068
                // CM-03); its release is nobody's.
                let control = self.pointer(Pointer::Secondary);
                self.after(event_loop, control);
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let control = self.pointer(Pointer::Button {
                    pressed: state == ElementState::Pressed,
                });
                self.after(event_loop, control);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                let control = self.pointer(Pointer::Secondary);
                self.after(event_loop, control);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: button @ (MouseButton::Back | MouseButton::Forward),
                ..
            } => {
                // The mouse's Back and Forward buttons (MUI-068 SC-05).
                let command = if button == MouseButton::Back {
                    StandardCommand::Back
                } else {
                    StandardCommand::Forward
                };
                let input = self.surface.standard_button(command);
                self.input(event_loop, input);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let input = match delta {
                    MouseScrollDelta::LineDelta(_, steps) => {
                        self.surface.wheel_steps(f64::from(steps))
                    }
                    MouseScrollDelta::PixelDelta(position) => self.surface.wheel_pixels(position.y),
                };
                self.input(event_loop, input);
            }
            _ => {}
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Access(event) => self.access(event_loop, event),
            #[cfg(target_os = "linux")]
            UserEvent::Pen => self.pump_pen(event_loop),
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // Tablet events winit read with its own, should the reader thread
        // not have moved them to the pen's queue yet.
        #[cfg(target_os = "linux")]
        self.pump_pen(event_loop);
        let Some(interval) = self.app.poll_interval() else {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        };
        let now = Instant::now();
        let due = *self.next_poll.get_or_insert(now + interval);
        if now >= due {
            self.next_poll = Some(now + interval);
            let control = self.app.poll(&mut self.surface);
            self.after(event_loop, control);
        }
        if let Some(next) = self.next_poll {
            event_loop.set_control_flow(ControlFlow::WaitUntil(next));
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        // The pen's guest connection must not outlive winit's.
        #[cfg(target_os = "linux")]
        {
            self.pen = None;
        }
    }
}
