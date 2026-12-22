//! the Save Editor's own window, beside the game's and of any size; save_editor_window.rs is what it shows
//! put into Zakuro by fix_zakuro.py

use std::path::Path;
use std::time::{Duration, Instant};

use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowId};

use zakuro_common::Screen;
use zakuro_core::cheats::scripts::{EditorRequest, Scripts};
use zakuro_gpu::{PresentError, RendererKind, ScreenImage};

use crate::gui::Gui;
use crate::menus::save_editor_window::SaveEditor;
use crate::present::Backend;

/// the window to begin with and the least it can be, in points
const SIZE: (f64, f64) = (1080.0, 760.0);
const LEAST_SIZE: (f64, f64) = (420.0, 320.0);
/// it's drawn in the game's thread: at most this often while it's used, and otherwise to notice what the scripts answered
const IN_USE: Duration = Duration::from_millis(30);
const IDLE: Duration = Duration::from_millis(250);
/// how long after the last event it counts as used, egui's animations are over by then
const USED_FOR: Duration = Duration::from_millis(600);

pub struct EditorWindow {
    gui: Gui,
    // before the window it draws in, fields are dropped in this order
    backend: Backend,
    window: Window,
    drawn: Option<Instant>,
    used: Instant,
}

impl EditorWindow {
    /// renderer: what the game's window is drawn with, OpenGL is tried when that's not it
    pub fn open(event_loop: &ActiveEventLoop, renderer: RendererKind) -> Result<EditorWindow, String> {
        let attributes = Window::default_attributes()
            .with_title("Dragon Ball Fusions - Save Editor")
            .with_inner_size(winit::dpi::LogicalSize::new(SIZE.0, SIZE.1))
            .with_min_inner_size(winit::dpi::LogicalSize::new(LEAST_SIZE.0, LEAST_SIZE.1))
            .with_window_icon(crate::window_icon::window_icon());
        let (window, backend) = Backend::create(event_loop, attributes.clone(), renderer).or_else(|error| {
            if renderer == RendererKind::OpenGl {
                return Err(error);
            }
            log::warn!("the Save Editor's window couldn't use {renderer:?}, {error}, trying OpenGL");
            Backend::create(event_loop, attributes, RendererKind::OpenGl)
        })?;
        backend.dont_wait();
        Ok(EditorWindow { gui: Gui::new(&window), backend, window, drawn: None, used: Instant::now() })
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

    pub fn redraw_when_due(&self) {
        let wait = if self.used.elapsed() < USED_FOR || self.gui.ctx.has_requested_repaint() { IN_USE } else { IDLE };
        if self.drawn.is_none_or(|drawn| drawn.elapsed() >= wait) {
            self.window.request_redraw();
        }
    }

    /// draws it and returns what it asks of the scripts
    pub fn draw(&mut self, editor: &mut SaveEditor, scripts: &Scripts, rom: &Path) -> Vec<EditorRequest> {
        self.drawn = Some(Instant::now());
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            // minimized
            return Vec::new();
        }
        let mut asked = Vec::new();
        let overlay = self.gui.frame(&self.window, |ui| asked.extend(editor.show(ui, scripts, rom)));
        // the presenter shows a console's screens under the interface, which covers them here
        let blank = |screen: Screen| ScreenImage { width: screen.width(), height: screen.height(), pixels: &[], gpu: None };
        match self.backend.present(blank(Screen::Top), blank(Screen::Bottom), blank(Screen::Top), &overlay) {
            Ok(()) | Err(PresentError::OutOfDate) => {}
            Err(error) => log::warn!("the Save Editor's window: {error}"),
        }
        asked
    }
}

impl Drop for EditorWindow {
    fn drop(&mut self) {
        // an OpenGL presenter deletes its textures, which has to happen in its own context
        self.backend.make_current();
    }
}
