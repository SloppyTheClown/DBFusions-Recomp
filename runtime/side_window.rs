//! a window of its own beside the game's, of any size: the Save Editor's (save_editor_window.rs is what it shows) and the one for the 3DS
//! (console_window.rs)
//! put into Zakuro by fix_zakuro.py

use std::time::{Duration, Instant};

use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowId};

use zakuro_common::Screen;
use zakuro_gpu::{PresentError, RendererKind, ScreenImage};

use crate::gui::Gui;
use crate::present::Backend;

/// a window's title, its size to begin with and the least it can be, in points
pub type About = (&'static str, (f64, f64), (f64, f64));
pub const SAVE_EDITOR: About = ("Dragon Ball Fusions - Save Editor", (1080.0, 760.0), (420.0, 320.0));
/// it's drawn in the game's thread: at most this often while it's used, and otherwise to notice what the scripts answered
const IN_USE: Duration = Duration::from_millis(30);
const IDLE: Duration = Duration::from_millis(250);
/// how long after the last event it counts as used, egui's animations are over by then
const USED_FOR: Duration = Duration::from_millis(600);

pub struct SideWindow {
    gui: Gui,
    // before the window it draws in, fields are dropped in this order
    backend: Backend,
    window: Window,
    drawn: Option<Instant>,
    used: Instant,
}

impl SideWindow {
    /// renderer: what the game's window is drawn with, OpenGL is tried when that's not it
    pub fn open(event_loop: &ActiveEventLoop, renderer: RendererKind, (title, size, least): About) -> Result<SideWindow, String> {
        let attributes = Window::default_attributes()
            .with_title(title)
            .with_inner_size(winit::dpi::LogicalSize::new(size.0, size.1))
            .with_min_inner_size(winit::dpi::LogicalSize::new(least.0, least.1))
            .with_window_icon(crate::window_icon::window_icon());
        let (window, backend) = Backend::create(event_loop, attributes.clone(), renderer).or_else(|error| {
            if renderer == RendererKind::OpenGl {
                return Err(error);
            }
            log::warn!("the window {title} couldn't use {renderer:?}, {error}, trying OpenGL");
            Backend::create(event_loop, attributes, RendererKind::OpenGl)
        })?;
        backend.dont_wait();
        Ok(SideWindow { gui: Gui::new(&window), backend, window, drawn: None, used: Instant::now() })
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    pub fn to_front(&self) {
        crate::present::bring_to_front(&self.window);
    }

    /// an event of this window; true when it's to be closed
    pub fn event(&mut self, event: &WindowEvent) -> bool {
        if !matches!(event, WindowEvent::RedrawRequested) {
            self.gui.event(&self.window, event);
            self.used = Instant::now();
        }
        if let WindowEvent::Resized(size) = event {
            self.backend.resize(size.width, size.height);
        }
        matches!(event, WindowEvent::CloseRequested)
    }

    /// Should it be drawn now? The program then does so itself instead of asking Windows for a redraw: the game's window asks for one all the
    /// time, and Windows serves the upper window first, so one behind the game's was never drawn
    pub fn is_due(&self) -> bool {
        let wait = if self.used.elapsed() < USED_FOR || self.gui.ctx.has_requested_repaint() { IN_USE } else { IDLE };
        self.drawn.is_none_or(|drawn| drawn.elapsed() >= wait)
    }

    pub fn is_minimized(&self) -> bool {
        self.window.is_minimized().unwrap_or(false)
    }

    /// draws it, unless it is minimized
    pub fn draw(&mut self, show: impl FnMut(&mut egui::Ui)) {
        self.drawn = Some(Instant::now());
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            // minimized
            return;
        }
        let overlay = self.gui.frame(&self.window, show);
        // the presenter shows a console's screens under the interface, which covers them here
        let blank = |screen: Screen| ScreenImage { width: screen.width(), height: screen.height(), pixels: &[], gpu: None };
        match self.backend.present(blank(Screen::Top), blank(Screen::Bottom), blank(Screen::Top), &overlay) {
            Ok(()) | Err(PresentError::OutOfDate) => {}
            Err(error) => log::warn!("a window beside the game's: {error}"),
        }
    }
}

impl Drop for SideWindow {
    fn drop(&mut self) {
        // an OpenGL presenter deletes its textures, which has to happen in its own context
        self.backend.make_current();
    }
}
