mod acp;
mod canvas;
mod font;
mod markdown;
mod theme;
mod ui;

use std::env;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::Arc;

use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::{read, write};
use rustix::pipe::{PipeFlags, pipe_with};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_keyboard::{self, KeyState, WlKeyboard};
use wayland_client::protocol::wl_pointer::{self, ButtonState, WlPointer};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::{self, Capability, WlSeat};
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1;
use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3;
use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::{
    self, ContentHint, ContentPurpose, ZwpTextInputV3,
};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use wayland_protocols::xdg::decoration::zv1::client::zxdg_decoration_manager_v1::ZxdgDecorationManagerV1;
use wayland_protocols::xdg::decoration::zv1::client::zxdg_toplevel_decoration_v1::{
    Mode as DecorationMode, ZxdgToplevelDecorationV1,
};
use wayland_protocols::xdg::shell::client::xdg_surface::XdgSurface;
use wayland_protocols::xdg::shell::client::xdg_toplevel::XdgToplevel;
use wayland_protocols::xdg::shell::client::xdg_wm_base::XdgWmBase;

use crate::acp::AcpClient;
use crate::canvas::{Canvas, ShmSurface};
use crate::font::FontCache;
use std::process::Command;
use std::sync::mpsc;
use crate::ui::{PickerRequest, UiState};

enum PickerResult {
    Attachments(Vec<String>),
    Workdir(String),
    Cancelled,
    Error(String),
}

const INITIAL_W: u32 = 1120;
const INITIAL_H: u32 = 760;

struct App {
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    wm_base: Option<XdgWmBase>,
    decoration_mgr: Option<ZxdgDecorationManagerV1>,
    text_input_mgr: Option<ZwpTextInputManagerV3>,
    frac_scale_mgr: Option<WpFractionalScaleManagerV1>,
    viewporter: Option<WpViewporter>,
    seat: Option<WlSeat>,
    pointer: Option<WlPointer>,
    keyboard: Option<WlKeyboard>,
    text_input: Option<ZwpTextInputV3>,

    surface: Option<WlSurface>,
    xdg_surface: Option<XdgSurface>,
    xdg_toplevel: Option<XdgToplevel>,
    decoration: Option<ZxdgToplevelDecorationV1>,
    viewport: Option<WpViewport>,
    frac_scale: Option<WpFractionalScaleV1>,

    shm_surface: ShmSurface,
    fonts: FontCache,
    ui: UiState,
    acp: Option<AcpClient>,
    waker: acp::Waker,
    picker_tx: mpsc::Sender<PickerResult>,
    picker_rx: mpsc::Receiver<PickerResult>,
    picker_busy: bool,

    logical_w: u32,
    logical_h: u32,
    scale: f32,
    configured: bool,
    dirty: bool,
    closed: bool,
    shift_down: bool,
    ctrl_down: bool,
    pending_preedit: Option<String>,
    pending_commit: Option<String>,
}

impl App {
    fn phys_size(&self) -> (u32, u32) {
        let w = (self.logical_w as f32 * self.scale).round().max(1.0) as u32;
        let h = (self.logical_h as f32 * self.scale).round().max(1.0) as u32;
        (w, h)
    }

    fn redraw(&mut self, qh: &QueueHandle<Self>) {
        if !self.configured || self.closed {
            return;
        }
        let (Some(shm), Some(surface)) = (&self.shm, &self.surface) else { return };
        let (pw, ph) = self.phys_size();
        if let Some(vp) = &self.viewport {
            vp.set_destination(self.logical_w as i32, self.logical_h as i32);
        }
        let Ok((buf, pixels)) = self.shm_surface.acquire(shm, qh, pw, ph) else {
            return;
        };
        let mut canvas = Canvas::new(pixels, pw, ph, self.scale, self.ui.palette.bg);
        self.ui.render(&mut canvas, &mut self.fonts, self.logical_w as f32, self.logical_h as f32);
        surface.attach(Some(buf), 0, 0);
        surface.damage_buffer(0, 0, pw as i32, ph as i32);
        surface.commit();
        self.dirty = false;
    }

    fn update_text_input(&self) {
        let Some(ti) = &self.text_input else { return };
        if self.ui.composer_focused {
            ti.enable();
            ti.set_content_type(ContentHint::None, ContentPurpose::Normal);
            let r = self.ui.composer_rect;
            if r.w > 0.0 && r.h > 0.0 {
                ti.set_cursor_rectangle(r.x as i32 + 32, r.y as i32 + 16, 2, 20);
            }
            ti.commit();
        } else {
            ti.disable();
            ti.commit();
        }
    }

    fn maybe_spawn_picker(&mut self) {
        let Some(req) = self.ui.pending_picker.take() else { return };
        if self.picker_busy {
            return;
        }
        self.picker_busy = true;
        let tx = self.picker_tx.clone();
        let waker = Arc::clone(&self.waker);
        std::thread::spawn(move || {
            let res = run_native_picker(req);
            let _ = tx.send(res);
            waker();
        });
    }
}

fn run_native_picker(req: PickerRequest) -> PickerResult {
    let mut cmd = Command::new("zenity");
    match &req {
        PickerRequest::Attachment => {
            cmd.args(["--file-selection", "--multiple", "--separator=\n", "--title=选择附件"]);
        }
        PickerRequest::Workdir(dir) => {
            let initial = format!("{}/", dir.trim_end_matches('/'));
            cmd.args(["--file-selection", "--directory", "--title=选择工作目录", "--filename", &initial]);
        }
    }
    match cmd.output() {
        Ok(out) if out.status.success() => {
            let s = String::from_utf8_lossy(&out.stdout);
            match req {
                PickerRequest::Attachment => {
                    let paths: Vec<String> = s
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .map(ToOwned::to_owned)
                        .collect();
                    if paths.is_empty() { PickerResult::Cancelled } else { PickerResult::Attachments(paths) }
                }
                PickerRequest::Workdir(_) => {
                    let dir = s.trim().to_owned();
                    if dir.is_empty() { PickerResult::Cancelled } else { PickerResult::Workdir(dir) }
                }
            }
        }
        Ok(_) => PickerResult::Cancelled,
        Err(e) => PickerResult::Error(format!("无法打开文件选择器 (zenity): {e}")),
    }
}

delegate_noop!(App: ignore WlCompositor);
delegate_noop!(App: ignore WlShm);
delegate_noop!(App: ignore WlShmPool);
delegate_noop!(App: ignore WlSurface);
delegate_noop!(App: ignore ZxdgDecorationManagerV1);
delegate_noop!(App: ignore ZxdgToplevelDecorationV1);
delegate_noop!(App: ignore ZwpTextInputManagerV3);
delegate_noop!(App: ignore WpFractionalScaleManagerV1);
delegate_noop!(App: ignore WpViewporter);
delegate_noop!(App: ignore WpViewport);

impl Dispatch<WpFractionalScaleV1, ()> for App {
    fn event(
        state: &mut Self,
        _proxy: &WpFractionalScaleV1,
        event: wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            let next = (scale as f32 / 120.0).clamp(1.0, 3.0);
            if (next - state.scale).abs() > 0.01 {
                state.scale = next;
                state.dirty = true;
            }
        }
    }
}

impl Dispatch<WlBuffer, usize> for App {
    fn event(
        state: &mut Self,
        _proxy: &WlBuffer,
        event: wayland_client::protocol::wl_buffer::Event,
        data: &usize,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if matches!(event, wayland_client::protocol::wl_buffer::Event::Release) {
            state.shm_surface.mark_released(*data);
        }
    }
}

impl Dispatch<WlRegistry, ()> for App {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wayland_client::protocol::wl_registry::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wayland_client::protocol::wl_registry::Event::Global { name, interface, version } = event {
            match interface.as_str() {
                "wl_compositor" => state.compositor = Some(registry.bind(name, version.min(6), qh, ())),
                "wl_shm" => state.shm = Some(registry.bind(name, version.min(1), qh, ())),
                "xdg_wm_base" => state.wm_base = Some(registry.bind(name, version.min(6), qh, ())),
                "zxdg_decoration_manager_v1" => state.decoration_mgr = Some(registry.bind(name, version.min(1), qh, ())),
                "zwp_text_input_manager_v3" => state.text_input_mgr = Some(registry.bind(name, version.min(1), qh, ())),
                "wp_fractional_scale_manager_v1" => state.frac_scale_mgr = Some(registry.bind(name, version.min(1), qh, ())),
                "wp_viewporter" => state.viewporter = Some(registry.bind(name, version.min(1), qh, ())),
                "wl_seat" => state.seat = Some(registry.bind(name, version.min(7), qh, ())),
                _ => {}
            }
        }
    }
}

impl Dispatch<XdgWmBase, ()> for App {
    fn event(
        _state: &mut Self,
        wm_base: &XdgWmBase,
        event: wayland_protocols::xdg::shell::client::xdg_wm_base::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wayland_protocols::xdg::shell::client::xdg_wm_base::Event::Ping { serial } = event {
            wm_base.pong(serial);
        }
    }
}

impl Dispatch<XdgSurface, ()> for App {
    fn event(
        state: &mut Self,
        xdg_surface: &XdgSurface,
        event: wayland_protocols::xdg::shell::client::xdg_surface::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wayland_protocols::xdg::shell::client::xdg_surface::Event::Configure { serial } = event {
            xdg_surface.ack_configure(serial);
            state.configured = true;
            state.dirty = true;
            state.redraw(qh);
        }
    }
}

impl Dispatch<XdgToplevel, ()> for App {
    fn event(
        state: &mut Self,
        _toplevel: &XdgToplevel,
        event: wayland_protocols::xdg::shell::client::xdg_toplevel::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            wayland_protocols::xdg::shell::client::xdg_toplevel::Event::Configure { width, height, .. } => {
                if width > 0 && height > 0 {
                    let (w, h) = (width as u32, height as u32);
                    if w != state.logical_w || h != state.logical_h {
                        state.logical_w = w;
                        state.logical_h = h;
                        state.dirty = true;
                    }
                }
            }
            wayland_protocols::xdg::shell::client::xdg_toplevel::Event::Close => {
                state.closed = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for App {
    fn event(
        state: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(caps) } = event {
            if caps.contains(Capability::Pointer) && state.pointer.is_none() {
                state.pointer = Some(seat.get_pointer(qh, ()));
            }
            if caps.contains(Capability::Keyboard) && state.keyboard.is_none() {
                state.keyboard = Some(seat.get_keyboard(qh, ()));
            }
            if state.text_input.is_none()
                && let Some(mgr) = &state.text_input_mgr
            {
                state.text_input = Some(mgr.get_text_input(seat, qh, ()));
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for App {
    fn event(
        state: &mut Self,
        _pointer: &WlPointer,
        event: wl_pointer::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Motion { surface_x, surface_y, .. } => {
                state.ui.pointer_x = surface_x as f32;
                state.ui.pointer_y = surface_y as f32;
                state.dirty = true;
            }
            wl_pointer::Event::Leave { .. } => {
                state.ui.pointer_x = -1.0;
                state.ui.pointer_y = -1.0;
                state.dirty = true;
            }
            wl_pointer::Event::Button { button, state: WEnum::Value(ButtonState::Pressed), .. } => {
                if button == 0x110 {
                    if let Some(action) = state.ui.hit_test(state.ui.pointer_x, state.ui.pointer_y) {
                        let acp_ref = state.acp.as_ref();
                        state.ui.handle_action(action, acp_ref);
                        state.maybe_spawn_picker();
                        state.update_text_input();
                        state.dirty = true;
                    } else if state.ui.plus_menu_open {
                        state.ui.plus_menu_open = false;
                        state.dirty = true;
                    }
                }
            }
            wl_pointer::Event::Axis { axis: WEnum::Value(wl_pointer::Axis::VerticalScroll), value, .. } => {
                state.ui.scroll_at((value as f32) * 3.0);
                state.dirty = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, ()> for App {
    fn event(
        state: &mut Self,
        _keyboard: &WlKeyboard,
        event: wl_keyboard::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Modifiers { mods_depressed, .. } => {
                state.shift_down = (mods_depressed & 1) != 0;
                state.ctrl_down = (mods_depressed & 4) != 0;
            }
            wl_keyboard::Event::Key { key, state: WEnum::Value(KeyState::Pressed), .. } => {
                if state.ctrl_down {
                    match key {
                        48 => { state.ui.sidebar_open = !state.ui.sidebar_open; state.dirty = true; return; } // Ctrl+B
                        20 => { state.ui.toggle_theme(); state.dirty = true; return; } // Ctrl+T
                        49 => {
                            let acp_ref = state.acp.as_ref();
                            state.ui.handle_action(ui::HitAction::NewSession, acp_ref);
                            state.dirty = true;
                            return;
                        } // Ctrl+N
                        47 => { state.ui.paste_from_clipboard(); state.dirty = true; return; } // Ctrl+V
                        22 => { state.ui.clear_to_start(); state.dirty = true; return; } // Ctrl+U
                        _ => {}
                    }
                }
                match key {
                    1 => {
                        state.ui.plus_menu_open = false;
                        state.ui.preedit.clear();
                        state.ui.toast = None;
                        state.dirty = true;
                    } // Esc
                    14 => { state.ui.backspace(); state.dirty = true; } // Backspace
                    111 => { state.ui.delete_forward(); state.dirty = true; } // Delete
                    105 => { state.ui.move_left(); state.dirty = true; } // Left
                    106 => { state.ui.move_right(); state.dirty = true; } // Right
                    102 => { state.ui.cursor = 0; state.dirty = true; } // Home
                    107 => { state.ui.cursor = state.ui.input.len(); state.dirty = true; } // End
                    104 => { state.ui.scroll_at(-240.0); state.dirty = true; } // PageUp
                    109 => { state.ui.scroll_at(240.0); state.dirty = true; } // PageDown
                    28 | 96 => {
                        if state.shift_down {
                            state.ui.insert_text("\n");
                        } else {
                            let acp_ref = state.acp.as_ref();
                            state.ui.submit_or_cancel(acp_ref);
                        }
                        state.dirty = true;
                    }
                    _ => {
                        if !state.ctrl_down
                            && let Some(ch) = evdev_to_ascii(key, state.shift_down)
                        {
                            let mut buf = [0u8; 4];
                            state.ui.insert_text(ch.encode_utf8(&mut buf));
                            state.dirty = true;
                        }
                    }
                }
            }
            wl_keyboard::Event::Enter { .. } => state.update_text_input(),
            _ => {}
        }
    }
}

impl Dispatch<ZwpTextInputV3, ()> for App {
    fn event(
        state: &mut Self,
        _ti: &ZwpTextInputV3,
        event: zwp_text_input_v3::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            zwp_text_input_v3::Event::Enter { .. } => state.update_text_input(),
            zwp_text_input_v3::Event::PreeditString { text, .. } => {
                state.pending_preedit = Some(text.unwrap_or_default());
            }
            zwp_text_input_v3::Event::CommitString { text } => {
                state.pending_commit = text;
            }
            zwp_text_input_v3::Event::Done { .. } => {
                if let Some(p) = state.pending_preedit.take() {
                    state.ui.preedit = p;
                    state.dirty = true;
                }
                if let Some(c) = state.pending_commit.take() {
                    state.ui.preedit.clear();
                    state.ui.insert_text(&c);
                    state.dirty = true;
                }
            }
            _ => {}
        }
    }
}

fn evdev_to_ascii(code: u32, shift: bool) -> Option<char> {
    let pair = match code {
        2 => ('1', '!'), 3 => ('2', '@'), 4 => ('3', '#'), 5 => ('4', '$'), 6 => ('5', '%'),
        7 => ('6', '^'), 8 => ('7', '&'), 9 => ('8', '*'), 10 => ('9', '('), 11 => ('0', ')'),
        12 => ('-', '_'), 13 => ('=', '+'),
        16 => ('q', 'Q'), 17 => ('w', 'W'), 18 => ('e', 'E'), 19 => ('r', 'R'), 20 => ('t', 'T'),
        21 => ('y', 'Y'), 22 => ('u', 'U'), 23 => ('i', 'I'), 24 => ('o', 'O'), 25 => ('p', 'P'),
        26 => ('[', '{'), 27 => (']', '}'),
        30 => ('a', 'A'), 31 => ('s', 'S'), 32 => ('d', 'D'), 33 => ('f', 'F'), 34 => ('g', 'G'),
        35 => ('h', 'H'), 36 => ('j', 'J'), 37 => ('k', 'K'), 38 => ('l', 'L'),
        39 => (';', ':'), 40 => ('\'', '"'), 41 => ('`', '~'), 43 => ('\\', '|'),
        44 => ('z', 'Z'), 45 => ('x', 'X'), 46 => ('c', 'C'), 47 => ('v', 'V'), 48 => ('b', 'B'),
        49 => ('n', 'N'), 50 => ('m', 'M'), 51 => (',', '<'), 52 => ('.', '>'), 53 => ('/', '?'),
        57 => (' ', ' '),
        _ => return None,
    };
    Some(if shift { pair.1 } else { pair.0 })
}

fn find_litemiyu_bin() -> String {
    if let Ok(p) = env::var("LITEMIYU_BIN")
        && !p.is_empty()
    {
        return p;
    }
    if let Ok(home) = env::var("HOME") {
        let local = format!("{home}/.local/bin/litemiyu");
        if std::path::Path::new(&local).exists() {
            return local;
        }
    }
    "litemiyu".to_owned()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cwd = env::current_dir()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| ".".to_owned());
    let fonts = FontCache::load()?;
    let (wake_rx, wake_tx): (OwnedFd, OwnedFd) = pipe_with(PipeFlags::CLOEXEC | PipeFlags::NONBLOCK)?;
    let wake_tx = Arc::new(wake_tx);

    let mut ui = UiState::new(cwd);
    let tx = Arc::clone(&wake_tx);
    let waker: acp::Waker = Arc::new(move || {
        let _ = write(&*tx, &[1u8]);
    });
    let bin = find_litemiyu_bin();
    let acp = match AcpClient::spawn(&bin, Some(Arc::clone(&waker))) {
        Ok(client) => Some(client),
        Err(e) => {
            ui.status_banner = Some(e);
            None
        }
    };
    let (picker_tx, picker_rx) = mpsc::channel();

    let conn = Connection::connect_to_env()?;
    let mut event_queue = conn.new_event_queue::<App>();
    let qh = event_queue.handle();
    let display = conn.display();
    let _registry = display.get_registry(&qh, ());

    let mut app = App {
        compositor: None,
        shm: None,
        wm_base: None,
        decoration_mgr: None,
        text_input_mgr: None,
        frac_scale_mgr: None,
        viewporter: None,
        seat: None,
        pointer: None,
        keyboard: None,
        text_input: None,
        surface: None,
        xdg_surface: None,
        xdg_toplevel: None,
        decoration: None,
        viewport: None,
        frac_scale: None,
        shm_surface: ShmSurface::default(),
        fonts,
        ui,
        acp,
        waker,
        picker_tx,
        picker_rx,
        picker_busy: false,
        logical_w: INITIAL_W,
        logical_h: INITIAL_H,
        scale: 1.0,
        configured: false,
        dirty: true,
        closed: false,
        shift_down: false,
        ctrl_down: false,
        pending_preedit: None,
        pending_commit: None,
    };

    event_queue.roundtrip(&mut app)?;

    let compositor = app.compositor.as_ref().ok_or("compositor missing")?.clone();
    let wm_base = app.wm_base.as_ref().ok_or("xdg_wm_base missing")?.clone();

    let surface = compositor.create_surface(&qh, ());
    let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
    let xdg_toplevel = xdg_surface.get_toplevel(&qh, ());
    xdg_toplevel.set_title("御剑 LiteMiyu".to_owned());
    xdg_toplevel.set_app_id("litemiyu-desktop".to_owned());
    xdg_toplevel.set_min_size(640, 480);

    if let Some(mgr) = &app.decoration_mgr {
        let dec = mgr.get_toplevel_decoration(&xdg_toplevel, &qh, ());
        dec.set_mode(DecorationMode::ServerSide);
        app.decoration = Some(dec);
    }
    if let Some(vp) = &app.viewporter {
        app.viewport = Some(vp.get_viewport(&surface, &qh, ()));
    }
    if let Some(fm) = &app.frac_scale_mgr {
        app.frac_scale = Some(fm.get_fractional_scale(&surface, &qh, ()));
    }

    surface.commit();
    app.surface = Some(surface);
    app.xdg_surface = Some(xdg_surface);
    app.xdg_toplevel = Some(xdg_toplevel);

    // Zero-polling event loop
    while !app.closed {
        event_queue.dispatch_pending(&mut app)?;

        let mut drain_buf = [0u8; 64];
        while read(&wake_rx, &mut drain_buf).is_ok_and(|n| n > 0) {}

        let mut drained = Vec::new();
        if let Some(client) = &app.acp {
            while let Some(ev) = client.try_recv() {
                drained.push(ev);
            }
        }
        if !drained.is_empty() {
            for ev in drained {
                let acp_ref = app.acp.as_ref();
                app.ui.apply_event(ev, acp_ref);
            }
            app.dirty = true;
        }

        while let Ok(res) = app.picker_rx.try_recv() {
            app.picker_busy = false;
            match res {
                PickerResult::Attachments(paths) => app.ui.add_attachments(paths),
                PickerResult::Workdir(dir) => app.ui.set_workdir(dir),
                PickerResult::Cancelled => {}
                PickerResult::Error(msg) => app.ui.toast = Some(msg),
            }
            app.dirty = true;
        }

        if app.dirty && app.configured {
            app.redraw(&qh);
        }

        conn.flush()?;

        if let Some(guard) = conn.prepare_read() {
            let wl_fd = guard.connection_fd();
            let wake_fd = wake_rx.as_fd();
            let mut fds = [
                PollFd::new(&wl_fd, PollFlags::IN),
                PollFd::new(&wake_fd, PollFlags::IN),
            ];
            let _ = poll(&mut fds, None);
            if fds[0].revents().contains(PollFlags::IN) {
                let _ = guard.read();
            } else {
                drop(guard);
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acp::protocol::AcpEvent;
    use std::time::{Duration, Instant};

    #[test]
    fn test_font_em_scale_cjk_and_latin() {
        let mut fonts = FontCache::load().expect("fonts");
        let cjk = fonts.glyph('中', 14.0, font::FontFace::Sans);
        assert!(
            (cjk.advance - 14.0).abs() < 1.0,
            "expected CJK '中' advance ~14.0px, got {}",
            cjk.advance
        );
        let lat = fonts.glyph('A', 14.0, font::FontFace::Sans);
        assert!(
            lat.advance > 8.0 && lat.advance < 12.0,
            "expected Latin 'A' advance ~9-10px, got {}",
            lat.advance
        );
    }

    #[test]
    fn test_markdown_streaming_parse() {
        let md = "## 标题\n\n- 列表项\n\n```rust\nfn main() {\n";
        let blocks = markdown::parse_streaming(md);
        assert_eq!(blocks.len(), 3);
        assert!(matches!(blocks[2], markdown::MdBlock::CodeBlock { closed: false, .. }));
    }

    #[test]
    fn test_session_load_preserves_replayed_items() {
        let mut ui = UiState::new("/tmp".to_owned());
        ui.apply_event(
            AcpEvent::UserMessageChunk {
                session_id: "s1".to_owned(),
                text: "你好".to_owned(),
            },
            None,
        );
        ui.apply_event(
            AcpEvent::AgentTextChunk {
                session_id: "s1".to_owned(),
                text: "在的".to_owned(),
            },
            None,
        );
        ui.apply_event(
            AcpEvent::SessionOpened {
                session_id: "s1".to_owned(),
                cwd: "/tmp".to_owned(),
                config_options: Vec::new(),
                history_cursor: None,
                has_more_history: false,
                preset_name: Some("全部功能".to_owned()),
            },
            None,
        );
        assert_eq!(ui.active_session_id.as_deref(), Some("s1"));
        assert_eq!(ui.active_preset, "全部功能");
        assert_eq!(ui.items.len(), 2);
    }

    #[test]
    fn test_cpu_canvas_renders_home_and_chat() {
        let mut fonts = FontCache::load().expect("fonts");
        let mut ui = UiState::new("/home/shorin".to_owned());
        let mut buf = vec![0u32; 960 * 640];
        let mut canvas = Canvas::new(&mut buf, 960, 640, 1.0, ui.palette.bg);
        ui.render(&mut canvas, &mut fonts, 960.0, 640.0);
        assert!(buf.iter().any(|&px| px != ui.palette.bg.to_xrgb()));
    }

    #[test]
    fn test_plus_menu_and_attachments() {
        let mut fonts = FontCache::load().expect("fonts");
        let mut ui = UiState::new("/home/shorin".to_owned());
        let mut buf = vec![0u32; 960 * 640];
        {
            let mut canvas = Canvas::new(&mut buf, 960, 640, 1.0, ui.palette.bg);
            ui.render(&mut canvas, &mut fonts, 960.0, 640.0);
        }
        let pb = ui.plus_btn_rect;
        assert!(pb.w > 0.0 && pb.h > 0.0);
        let act = ui.hit_test(pb.x + pb.w * 0.5, pb.y + pb.h * 0.5);
        assert_eq!(act, Some(ui::HitAction::TogglePlusMenu));
        ui.handle_action(ui::HitAction::TogglePlusMenu, None);
        assert!(ui.plus_menu_open);

        {
            let mut canvas = Canvas::new(&mut buf, 960, 640, 1.0, ui.palette.bg);
            ui.render(&mut canvas, &mut fonts, 960.0, 640.0);
        }
        assert!(ui.hits.iter().any(|h| h.action == ui::HitAction::PickAttachment));
        assert!(ui.hits.iter().any(|h| h.action == ui::HitAction::PickWorkdir));

        ui.handle_action(ui::HitAction::PickAttachment, None);
        assert!(!ui.plus_menu_open);
        assert_eq!(ui.pending_picker, Some(PickerRequest::Attachment));

        ui.add_attachments(vec!["/tmp/a.png".to_owned(), "/tmp/a.png".to_owned(), "/tmp/b.rs".to_owned()]);
        assert_eq!(ui.attachments.len(), 2);
        ui.handle_action(ui::HitAction::RemoveAttachment(0), None);
        assert_eq!(ui.attachments, vec!["/tmp/b.rs".to_owned()]);

        ui.set_workdir("/tmp/proj".to_owned());
        assert_eq!(ui.cwd, "/tmp/proj");
    }

    #[test]
    fn test_acp_handshake_isolated() {
        let bin = find_litemiyu_bin();
        let tmp = format!("/tmp/litemiyu-cpu-test-{}", std::process::id());
        let _ = std::fs::create_dir_all(format!("{tmp}/.config"));
        let _ = std::fs::create_dir_all(format!("{tmp}/.local/share"));
        let client = AcpClient::spawn_with_env(
            &bin,
            None,
            &[
                ("HOME", &tmp),
                ("XDG_CONFIG_HOME", &format!("{tmp}/.config")),
                ("XDG_DATA_HOME", &format!("{tmp}/.local/share")),
            ],
        )
        .expect("spawn litemiyu acp");

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut connected = false;
        let mut listed = false;
        while Instant::now() < deadline && !listed {
            if let Some(ev) = client.try_recv() {
                match ev {
                    AcpEvent::Connected { .. } => {
                        connected = true;
                        client.list_sessions();
                    }
                    AcpEvent::SessionsListed(_) => {
                        listed = true;
                    }
                    _ => {}
                }
            } else {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        drop(client);
        let _ = std::fs::remove_dir_all(&tmp);
        assert!(connected, "ACP initialize did not complete");
        assert!(listed, "ACP session/list did not return");
    }
}
