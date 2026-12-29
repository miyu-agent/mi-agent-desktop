mod acp;
mod font;
mod gpu;
mod markdown;
mod render;
mod shm;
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
use wayland_client::protocol::wl_keyboard::{KeyState, WlKeyboard};
use wayland_client::protocol::wl_pointer::{Axis, ButtonState, WlPointer};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::{Capability, WlSeat};
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1;
use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3;
use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::{
    ChangeCause, ContentHint, ContentPurpose, ZwpTextInputV3,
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
use crate::font::FontCache;
use crate::gpu::VulkanRenderer;
use crate::shm::ShmFallback;
use crate::ui::UiState;

const INITIAL_W: u32 = 1280;
const INITIAL_H: u32 = 820;

enum Backend {
    Vulkan(Box<VulkanRenderer>),
    Shm(Box<ShmFallback>),
}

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

    backend: Backend,
    fonts: FontCache,
    ui: UiState,
    acp: Option<AcpClient>,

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
        let (pw, ph) = self.phys_size();
        if let Some(vp) = &self.viewport {
            vp.set_destination(self.logical_w as i32, self.logical_h as i32);
        }

        let scene = self.ui.build_scene(&mut self.fonts, self.logical_w as f32, self.logical_h as f32, self.scale);

        match &mut self.backend {
            Backend::Vulkan(vk) => {
                vk.mark_resize(pw, ph);
                if let Err(e) = vk.render(&scene, &mut self.fonts) {
                    eprintln!("Vulkan render error ({e}), falling back to wl_shm");
                    self.backend = Backend::Shm(Box::default());
                    self.ui.backend_label = "wl_shm".to_owned();
                    self.dirty = true;
                    return;
                }
            }
            Backend::Shm(shm_fb) => {
                let (Some(shm), Some(surface)) = (&self.shm, &self.surface) else { return };
                if let Ok(buf) = shm_fb.render(shm, qh, pw, ph, &scene, &self.fonts) {
                    surface.attach(Some(buf), 0, 0);
                    surface.damage_buffer(0, 0, pw as i32, ph as i32);
                    surface.commit();
                }
            }
        }
        self.dirty = false;
    }

    fn update_text_input(&self) {
        let Some(ti) = &self.text_input else { return };
        if self.ui.composer_focused {
            ti.enable();
            ti.set_content_type(ContentHint::None, ContentPurpose::Normal);
            let r = self.ui.composer_rect;
            if r.w > 0.0 && r.h > 0.0 {
                ti.set_cursor_rectangle(r.x as i32 + 18, r.y as i32 + 16, 2, 20);
            }
            ti.commit();
        } else {
            ti.disable();
            ti.commit();
        }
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
        if matches!(event, wayland_client::protocol::wl_buffer::Event::Release)
            && let Backend::Shm(fb) = &mut state.backend
        {
            fb.mark_released(*data);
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
                let w = if width > 0 { width as u32 } else { state.logical_w };
                let h = if height > 0 { height as u32 } else { state.logical_h };
                if w != state.logical_w || h != state.logical_h {
                    state.logical_w = w;
                    state.logical_h = h;
                    state.dirty = true;
                }
            }
            wayland_protocols::xdg::shell::client::xdg_toplevel::Event::Close => state.closed = true,
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for App {
    fn event(
        state: &mut Self,
        seat: &WlSeat,
        event: wayland_client::protocol::wl_seat::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wayland_client::protocol::wl_seat::Event::Capabilities { capabilities: WEnum::Value(caps) } = event {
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
        event: wayland_client::protocol::wl_pointer::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        use wayland_client::protocol::wl_pointer::Event;
        match event {
            Event::Enter { surface_x, surface_y, .. } | Event::Motion { surface_x, surface_y, .. } => {
                let nx = surface_x as f32;
                let ny = surface_y as f32;
                let prev = state.ui.hit_test(state.ui.pointer_x, state.ui.pointer_y);
                state.ui.pointer_x = nx;
                state.ui.pointer_y = ny;
                if prev != state.ui.hit_test(nx, ny) {
                    state.dirty = true;
                }
            }
            Event::Leave { .. } => {
                state.ui.pointer_x = -1.0;
                state.ui.pointer_y = -1.0;
                state.dirty = true;
            }
            Event::Button { button, state: WEnum::Value(ButtonState::Pressed), .. } => {
                if button == 272
                    && let Some(action) = state.ui.hit_test(state.ui.pointer_x, state.ui.pointer_y)
                {
                    let acp_ref = state.acp.as_ref();
                    state.ui.handle_action(action, acp_ref);
                    state.update_text_input();
                    state.dirty = true;
                }
            }
            Event::Axis { axis: WEnum::Value(Axis::VerticalScroll), value, .. } => {
                state.ui.scroll_at(value as f32 * 2.5);
                state.dirty = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, ()> for App {
    fn event(
        state: &mut Self,
        _kb: &WlKeyboard,
        event: wayland_client::protocol::wl_keyboard::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        use wayland_client::protocol::wl_keyboard::Event;
        match event {
            Event::Enter { .. } => state.update_text_input(),
            Event::Modifiers { mods_depressed, .. } => {
                state.shift_down = (mods_depressed & 1) != 0;
                state.ctrl_down = (mods_depressed & 4) != 0;
            }
            Event::Key { key, state: WEnum::Value(KeyState::Pressed), .. } => {
                if state.ctrl_down {
                    match key {
                        16 => { state.closed = true; return; } // Ctrl+Q
                        48 => { state.ui.sidebar_open = !state.ui.sidebar_open; state.dirty = true; return; } // Ctrl+B
                        23 => { state.ui.drawer_open = !state.ui.drawer_open; state.dirty = true; return; } // Ctrl+I
                        20 => { state.ui.toggle_theme(); state.dirty = true; return; } // Ctrl+T
                        47 => { state.ui.paste_from_clipboard(); state.dirty = true; return; } // Ctrl+V
                        22 => { state.ui.clear_to_start(); state.dirty = true; return; } // Ctrl+U
                        _ => {}
                    }
                }
                match key {
                    1 => { state.ui.preedit.clear(); state.ui.toast = None; state.dirty = true; } // Esc
                    14 => { state.ui.backspace(); state.dirty = true; } // Backspace
                    111 => { state.ui.delete_forward(); state.dirty = true; } // Delete
                    105 => { state.ui.move_left(); state.dirty = true; } // Left
                    106 => { state.ui.move_right(); state.dirty = true; } // Right
                    102 => { state.ui.cursor = 0; state.dirty = true; } // Home
                    107 => { state.ui.cursor = state.ui.input.len(); state.dirty = true; } // End
                    104 => { state.ui.scroll_at(-240.0); state.dirty = true; } // PageUp
                    109 => { state.ui.scroll_at(240.0); state.dirty = true; } // PageDown
                    28 => {
                        if state.shift_down {
                            state.ui.insert_text("\n");
                        } else {
                            let acp_ref = state.acp.as_ref();
                            state.ui.submit_or_cancel(acp_ref);
                        }
                        state.dirty = true;
                    }
                    _ => {
                        if state.ui.composer_focused
                            && !state.ctrl_down
                            && let Some(ch) = evdev_to_ascii(key, state.shift_down)
                        {
                            let mut buf = [0u8; 4];
                            state.ui.insert_text(ch.encode_utf8(&mut buf));
                            state.dirty = true;
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwpTextInputV3, ()> for App {
    fn event(
        state: &mut Self,
        ti: &ZwpTextInputV3,
        event: wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::Event;
        match event {
            Event::Enter { .. } => {
                ti.enable();
                ti.set_text_change_cause(ChangeCause::InputMethod);
                ti.commit();
            }
            Event::Leave { .. } => {
                ti.disable();
                ti.commit();
            }
            Event::PreeditString { text, .. } => {
                state.pending_preedit = Some(text.unwrap_or_default());
            }
            Event::CommitString { text: Some(t) } => {
                state.pending_commit = Some(t);
            }
            Event::Done { .. } => {
                if let Some(pre) = state.pending_preedit.take() {
                    state.ui.preedit = pre;
                    state.dirty = true;
                }
                if let Some(commit) = state.pending_commit.take() {
                    state.ui.preedit.clear();
                    state.ui.insert_text(&commit);
                    state.dirty = true;
                }
            }
            _ => {}
        }
    }
}

fn evdev_to_ascii(key: u32, shift: bool) -> Option<char> {
    let ch = match (key, shift) {
        (2, false) => '1', (2, true) => '!', (3, false) => '2', (3, true) => '@',
        (4, false) => '3', (4, true) => '#', (5, false) => '4', (5, true) => '$',
        (6, false) => '5', (6, true) => '%', (7, false) => '6', (7, true) => '^',
        (8, false) => '7', (8, true) => '&', (9, false) => '8', (9, true) => '*',
        (10, false) => '9', (10, true) => '(', (11, false) => '0', (11, true) => ')',
        (12, false) => '-', (12, true) => '_', (13, false) => '=', (13, true) => '+',
        (16, false) => 'q', (16, true) => 'Q', (17, false) => 'w', (17, true) => 'W',
        (18, false) => 'e', (18, true) => 'E', (19, false) => 'r', (19, true) => 'R',
        (20, false) => 't', (20, true) => 'T', (21, false) => 'y', (21, true) => 'Y',
        (22, false) => 'u', (22, true) => 'U', (23, false) => 'i', (23, true) => 'I',
        (24, false) => 'o', (24, true) => 'O', (25, false) => 'p', (25, true) => 'P',
        (26, false) => '[', (26, true) => '{', (27, false) => ']', (27, true) => '}',
        (30, false) => 'a', (30, true) => 'A', (31, false) => 's', (31, true) => 'S',
        (32, false) => 'd', (32, true) => 'D', (33, false) => 'f', (33, true) => 'F',
        (34, false) => 'g', (34, true) => 'G', (35, false) => 'h', (35, true) => 'H',
        (36, false) => 'j', (36, true) => 'J', (37, false) => 'k', (37, true) => 'K',
        (38, false) => 'l', (38, true) => 'L', (39, false) => ';', (39, true) => ':',
        (40, false) => '\'', (40, true) => '"', (41, false) => '`', (41, true) => '~',
        (43, false) => '\\', (43, true) => '|', (44, false) => 'z', (44, true) => 'Z',
        (45, false) => 'x', (45, true) => 'X', (46, false) => 'c', (46, true) => 'C',
        (47, false) => 'v', (47, true) => 'V', (48, false) => 'b', (48, true) => 'B',
        (49, false) => 'n', (49, true) => 'N', (50, false) => 'm', (50, true) => 'M',
        (51, false) => ',', (51, true) => '<', (52, false) => '.', (52, true) => '>',
        (53, false) => '/', (53, true) => '?', (57, _) => ' ',
        _ => return None,
    };
    Some(ch)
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
    let args: Vec<String> = env::args().collect();
    let mut scene: Option<String> = None;
    let mut force_shm = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--scene" if i + 1 < args.len() => {
                scene = Some(args[i + 1].clone());
                i += 2;
            }
            "--backend" if i + 1 < args.len() => {
                force_shm = args[i + 1] == "shm";
                i += 2;
            }
            _ => i += 1,
        }
    }

    let cwd = env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| ".".to_owned());
    let fonts = FontCache::load()?;
    let (wake_rx, wake_tx): (OwnedFd, OwnedFd) = pipe_with(PipeFlags::CLOEXEC | PipeFlags::NONBLOCK)?;
    let wake_tx = Arc::new(wake_tx);

    let mut ui = UiState::new(cwd);
    let acp = if let Some(sc) = scene {
        ui.load_demo_scene(&sc);
        None
    } else {
        let tx = Arc::clone(&wake_tx);
        let waker: acp::Waker = Arc::new(move || { let _ = write(&*tx, &[1u8]); });
        let bin = find_litemiyu_bin();
        match AcpClient::spawn(&bin, Some(waker)) {
            Ok(client) => Some(client),
            Err(e) => {
                ui.status_banner = Some(e);
                None
            }
        }
    };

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
        backend: Backend::Shm(Box::default()),
        fonts,
        ui,
        acp,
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
    xdg_toplevel.set_min_size(680, 500);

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

    // Initialize Vulkan CPU+GPU renderer (auto-fallback to wl_shm on error)
    if !force_shm {
        let wl_disp = conn.backend().display_ptr().cast();
        let wl_surf = surface.id().as_ptr().cast();
        let (pw, ph) = app.phys_size();
        match unsafe { VulkanRenderer::new(wl_disp, wl_surf, pw, ph) } {
            Ok(vk) => {
                app.backend = Backend::Vulkan(Box::new(vk));
                app.ui.backend_label = "Vulkan".to_owned();
            }
            Err(e) => {
                eprintln!("Vulkan unavailable ({e}), using wl_shm fallback");
                app.backend = Backend::Shm(Box::default());
                app.ui.backend_label = "wl_shm".to_owned();
            }
        }
    } else {
        app.ui.backend_label = "wl_shm".to_owned();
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
    fn test_liuyue_palette_loads() {
        let p = theme::Palette::load_with_fallback(None);
        // Should have clear luminance separation between panel and card
        assert_ne!(p.panel, p.card);
        assert_ne!(p.card, p.card_hover);
    }

    #[test]
    fn test_font_em_scale_cjk_and_latin() {
        let mut fonts = FontCache::load().expect("fonts");
        let cjk = fonts.glyph_mut('中', 14.0, font::FontFace::Sans);
        // True 1:1 em square: CJK fullwidth '中' advance should be ~14.0px (not ~9.7px)
        assert!(
            (cjk.advance - 14.0).abs() < 1.0,
            "expected CJK '中' advance ~14.0px, got {}",
            cjk.advance
        );
        let lat = fonts.glyph_mut('A', 14.0, font::FontFace::Sans);
        assert!(
            lat.advance > 8.0 && lat.advance < 12.0,
            "expected Latin 'A' advance ~9-10px, got {}",
            lat.advance
        );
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
                preset_name: None,
            },
            None,
        );
        assert_eq!(ui.active_session_id.as_deref(), Some("s1"));
        assert_eq!(ui.items.len(), 2, "SessionOpened must not wipe replayed messages");
    }

    #[test]
    fn test_markdown_streaming_parse() {
        let md = "## Title\n\n- item 1\n\n```rust\nfn main() {}\n";
        let blocks = markdown::parse(md);
        assert!(blocks.len() >= 3);
    }

    #[test]
    fn test_scene_and_cpu_fallback_render() {
        let mut fonts = FontCache::load().expect("load system fonts");
        let mut ui = UiState::new("/tmp".to_owned());
        ui.load_demo_scene("chat");
        let scene = ui.build_scene(&mut fonts, 1280.0, 820.0, 1.0);
        assert!(!scene.cmds.is_empty());
        assert!(!ui.hits.is_empty());
        let mut px = vec![0u32; 640 * 480];
        shm::rasterize_scene(&mut px, 640, 480, &scene, &fonts);
        assert!(px.iter().any(|&c| c != scene.bg.0));
    }

    #[test]
    fn test_acp_handshake_isolated() {
        let bin = find_litemiyu_bin();
        if !std::path::Path::new(&bin).exists() {
            return;
        }
        let tmp = format!("/tmp/litemiyu-desk-test-{}", std::process::id());
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let envs = [
            ("HOME", tmp.as_str()),
            ("XDG_CONFIG_HOME", tmp.as_str()),
            ("XDG_DATA_HOME", tmp.as_str()),
        ];
        let client = AcpClient::spawn_with_env(&bin, None, &envs).expect("spawn litemiyu acp");
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut connected = false;
        let mut listed = false;
        while Instant::now() < deadline && !(connected && listed) {
            while let Some(ev) = client.try_recv() {
                match ev {
                    AcpEvent::Connected { .. } => {
                        connected = true;
                        client.list_sessions();
                    }
                    AcpEvent::SessionsListed(_) => listed = true,
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        drop(client);
        let _ = std::fs::remove_dir_all(&tmp);
        assert!(connected, "expected Connected event from litemiyu acp");
        assert!(listed, "expected SessionsListed event from litemiyu acp");
    }
}
