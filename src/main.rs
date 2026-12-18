#![windows_subsystem = "windows"]

mod apps;
mod autostart;
mod gh;

use apps::{APPS, AppDef};
use eframe::egui::{
    self, Align, Color32, FontData, FontDefinitions, FontFamily, Layout, Pos2, Rect, RichText,
    Sense, Stroke, TextureHandle, TextureOptions, Vec2,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

// Colours from the website's :root.
const INK: Color32 = Color32::from_rgb(0x1f, 0x3f, 0x57);
const INK_HOVER: Color32 = Color32::from_rgb(0x0b, 0x21, 0x32);
const MUTED: Color32 = Color32::from_rgb(0x4d, 0x66, 0x77);
const LINE: Color32 = Color32::from_rgb(0x98, 0xa5, 0xad);
const BG: Color32 = Color32::from_rgb(0xe8, 0xeb, 0xea);
const ERR: Color32 = Color32::from_rgb(0x9b, 0x2c, 0x2c);

#[derive(Serialize, Deserialize, Clone, Default)]
struct Installed {
    tag: String,
    date: String,
    /// Exe path relative to the app's folder.
    exe: String,
}

#[derive(Serialize, Deserialize, Default)]
struct State {
    apps: BTreeMap<String, Installed>,
    /// Last release GitHub told us about, used when GitHub is unreachable or rate-limited.
    #[serde(default)]
    seen: BTreeMap<String, gh::Release>,
}

enum Msg {
    Latest(usize, Result<gh::Release, String>),
    Progress(usize, f32),
    Done(usize, Result<Installed, String>),
}

#[derive(Clone, PartialEq)]
enum Busy {
    No,
    Checking,
    Downloading(f32),
}

enum Action {
    Install,
    Launch,
    Auto(bool),
    Folder,
}

struct Row {
    def: &'static AppDef,
    tex: TextureHandle,
    latest: Option<Result<gh::Release, String>>,
    busy: Busy,
    selected: bool,
    auto: bool,
    note: Option<(String, bool)>, // (text, is_error)
    hover_since: Option<f64>,
    rect: Rect,
    branch_y: f32,
}

struct Suit {
    rows: Vec<Row>,
    state: State,
    root: PathBuf, // <exe dir>/ThermappticSuit
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    status: String,
}

fn main() -> eframe::Result {
    let icon = image::load_from_memory(include_bytes!("../assets/favicon.png"))
        .ok()
        .map(|i| {
            let i = i.to_rgba8();
            egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }
        });
    let mut vp = egui::ViewportBuilder::default()
        .with_title("ThermAPPtic Suit")
        .with_inner_size([920.0, 900.0])
        .with_min_inner_size([760.0, 680.0])
        .with_decorations(false);
    if let Some(i) = icon {
        vp = vp.with_icon(i);
    }
    eframe::run_native(
        "ThermAPPtic Suit",
        eframe::NativeOptions { viewport: vp, ..Default::default() },
        Box::new(|cc| Ok(Box::new(Suit::new(&cc.egui_ctx)))),
    )
}

fn setup_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();
    fonts.font_data.insert(
        "jb".into(),
        FontData::from_static(include_bytes!("../assets/JetBrainsMono-Regular.ttf")).into(),
    );
    fonts.families.insert(FontFamily::Proportional, vec!["jb".into()]);
    fonts.families.insert(FontFamily::Monospace, vec!["jb".into()]);
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::light();
    v.panel_fill = BG;
    v.window_fill = BG;
    v.extreme_bg_color = BG;
    v.override_text_color = Some(INK);
    v.selection.bg_fill = INK;
    v.selection.stroke = Stroke::new(1.5, BG);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.bg_stroke = Stroke::new(1.5, INK);
        w.fg_stroke = Stroke::new(1.5, INK);
        w.bg_fill = BG;
        w.weak_bg_fill = BG;
        w.corner_radius = egui::CornerRadius::ZERO;
    }
    v.widgets.hovered.bg_stroke = Stroke::new(1.5, INK_HOVER);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 4.0);
        s.spacing.icon_width = 14.0;
        s.spacing.icon_width_inner = 8.0;
        s.spacing.interact_size.y = 18.0;
    });
}

impl Suit {
    fn new(ctx: &egui::Context) -> Self {
        setup_style(ctx);
        let root = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.join("ThermappticSuit")))
            .unwrap_or_else(|| PathBuf::from("ThermappticSuit"));
        let state: State = std::fs::read_to_string(root.join("suit.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let (tx, rx) = channel();
        let rows = APPS
            .iter()
            .map(|def| {
                let img = image::load_from_memory(def.icon).expect("icon").to_rgba8();
                let ci = egui::ColorImage::from_rgba_unmultiplied(
                    [img.width() as usize, img.height() as usize],
                    img.as_raw(),
                );
                let opts = if def.pixel { TextureOptions::NEAREST } else { TextureOptions::LINEAR };
                Row {
                    def,
                    tex: ctx.load_texture(def.name, ci, opts),
                    latest: None,
                    busy: Busy::No,
                    selected: false,
                    auto: autostart::is_on(def.name),
                    note: None,
                    hover_since: None,
                    rect: Rect::NOTHING,
                    branch_y: 0.0,
                }
            })
            .collect();
        let mut s = Suit { rows, state, root, tx, rx, status: String::new() };
        s.check_all(ctx);
        s
    }

    fn app_dir(&self, i: usize) -> PathBuf {
        self.root.join(self.rows[i].def.name)
    }

    fn exe_path(&self, i: usize) -> Option<PathBuf> {
        let inst = self.state.apps.get(self.rows[i].def.name)?;
        let p = self.app_dir(i).join(&inst.exe);
        p.exists().then_some(p)
    }

    fn save(&self) {
        let _ = std::fs::create_dir_all(&self.root);
        if let Ok(s) = serde_json::to_string_pretty(&self.state) {
            let _ = std::fs::write(self.root.join("suit.json"), s);
        }
    }

    fn update_available(&self, i: usize) -> bool {
        let r = &self.rows[i];
        match (self.state.apps.get(r.def.name), &r.latest) {
            (Some(inst), Some(Ok(rel))) => inst.tag != rel.tag,
            _ => false,
        }
    }

    fn check_all(&mut self, ctx: &egui::Context) {
        for i in 0..self.rows.len() {
            if self.rows[i].busy != Busy::No {
                continue;
            }
            self.rows[i].busy = Busy::Checking;
            let (tx, ctx, repo) = (self.tx.clone(), ctx.clone(), self.rows[i].def.repo);
            std::thread::spawn(move || {
                let _ = tx.send(Msg::Latest(i, gh::latest(repo)));
                ctx.request_repaint();
            });
        }
        self.status = "# checking for updates...".into();
    }

    fn install(&mut self, i: usize, ctx: &egui::Context) {
        let Some(Ok(rel)) = self.rows[i].latest.clone() else { return };
        if matches!(self.rows[i].busy, Busy::Downloading(_)) {
            return;
        }
        self.rows[i].busy = Busy::Downloading(0.0);
        self.rows[i].note = None;
        let dir = self.app_dir(i);
        let hints = self.rows[i].def.exe_hints;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let mut last = 0.0f32;
            let res = gh::install(&rel, &dir, hints, |p| {
                if p - last > 0.01 || p >= 1.0 {
                    last = p;
                    let _ = tx.send(Msg::Progress(i, p));
                    ctx.request_repaint();
                }
            })
            .map(|exe| Installed { tag: rel.tag.clone(), date: rel.date.clone(), exe });
            let _ = tx.send(Msg::Done(i, res));
            ctx.request_repaint();
        });
    }

    fn pump(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Latest(i, r) => {
                    let name = self.rows[i].def.name.to_string();
                    let r = match r {
                        Ok(rel) => {
                            self.state.seen.insert(name, rel.clone());
                            self.save();
                            Ok(rel)
                        }
                        Err(e) => match self.state.seen.get(&name) {
                            Some(old) => Ok(old.clone()), // fall back to the last known release
                            None => Err(e),
                        },
                    };
                    self.rows[i].latest = Some(r);
                    self.rows[i].busy = Busy::No;
                    if self.rows.iter().all(|r| r.busy != Busy::Checking) {
                        let n = (0..self.rows.len()).filter(|&i| self.update_available(i)).count();
                        self.status = if n > 0 {
                            format!("# {n} update{} available", if n == 1 { "" } else { "s" })
                        } else {
                            "# up to date".into()
                        };
                    }
                }
                Msg::Progress(i, p) => self.rows[i].busy = Busy::Downloading(p),
                Msg::Done(i, r) => {
                    self.rows[i].busy = Busy::No;
                    match r {
                        Ok(inst) => {
                            self.state.apps.insert(self.rows[i].def.name.to_string(), inst);
                            self.rows[i].selected = false;
                            self.rows[i].note = Some(("installed".into(), false));
                            self.save();
                            // Keep an enabled autostart entry pointing at the right exe.
                            if self.rows[i].auto {
                                if let Some(p) = self.exe_path(i) {
                                    let _ = autostart::set(self.rows[i].def.name, Some(&p));
                                }
                            }
                        }
                        Err(e) => self.rows[i].note = Some((e, true)),
                    }
                }
            }
        }
    }

    fn set_auto(&mut self, i: usize, on: bool) {
        let name = self.rows[i].def.name;
        let res = if on {
            match self.exe_path(i) {
                Some(p) => autostart::set(name, Some(&p)),
                None => Err("not installed".into()),
            }
        } else {
            autostart::set(name, None)
        };
        match res {
            Ok(()) => self.rows[i].auto = on,
            Err(e) => self.rows[i].note = Some((e, true)),
        }
    }

    fn launch(&mut self, i: usize) {
        let Some(exe) = self.exe_path(i) else {
            self.rows[i].note = Some(("exe not found".into(), true));
            return;
        };
        let res = std::process::Command::new(&exe)
            .current_dir(exe.parent().unwrap_or(&self.root))
            .spawn();
        self.rows[i].note = match res {
            Ok(_) => Some(("started".into(), false)),
            Err(e) => Some((format!("could not start ({e})"), true)),
        };
    }
}

/// Text link in the website's style: ink, underlined, darker on hover.
fn link(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    let color = if enabled { INK } else { LINE };
    let rt = RichText::new(text).size(13.0).color(color);
    let resp = ui.add(egui::Label::new(rt).sense(if enabled { Sense::click() } else { Sense::hover() }));
    if enabled {
        let c = if resp.hovered() { INK_HOVER } else { INK };
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let y = resp.rect.bottom() - 1.0;
        ui.painter().line_segment(
            [Pos2::new(resp.rect.left(), y), Pos2::new(resp.rect.right(), y)],
            Stroke::new(1.0, c),
        );
    }
    resp
}

/// Flat square checkbox in the site's ink colour.
fn cbox(ui: &mut egui::Ui, on: &mut bool, label: &str, enabled: bool) -> egui::Response {
    let col = if enabled { INK } else { LINE };
    let text = RichText::new(label).size(13.0).color(col);
    let galley = egui::WidgetText::from(text).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Body,
    );
    let box_sz = 14.0;
    let gap = if label.is_empty() { 0.0 } else { 7.0 };
    let size = Vec2::new(box_sz + gap + galley.size().x, box_sz.max(galley.size().y));
    let (rect, mut resp) =
        ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    if enabled && resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let b = Rect::from_min_size(Pos2::new(rect.left(), rect.center().y - box_sz / 2.0), Vec2::splat(box_sz));
    let c = if enabled && resp.hovered() { INK_HOVER } else { col };
    let p = ui.painter();
    if *on {
        p.rect_filled(b, 0.0, c);
        p.line_segment([b.min + Vec2::new(3.0, 7.0), b.min + Vec2::new(6.0, 10.0)], Stroke::new(1.8, BG));
        p.line_segment([b.min + Vec2::new(6.0, 10.0), b.min + Vec2::new(11.0, 4.0)], Stroke::new(1.8, BG));
    } else {
        p.rect_stroke(b.shrink(0.75), 0.0, Stroke::new(1.5, c), egui::StrokeKind::Inside);
    }
    if !label.is_empty() {
        p.galley(Pos2::new(b.right() + gap, rect.center().y - galley.size().y / 2.0), galley, col);
    }
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Windows 10 gives an undecorated window a 1 px non-client strip on top (a dark line) and then
/// clips the last row at the bottom. Answering WM_NCCALCSIZE ourselves makes the client area the
/// whole window, so our own outline is the outermost pixel row on all four sides.
unsafe extern "system" fn no_frame_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
    _id: usize,
    _data: usize,
) -> isize {
    use windows_sys::Win32::UI::Shell::DefSubclassProc;
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_NCCALCSIZE;
    if msg == WM_NCCALCSIZE && wparam != 0 {
        return 0;
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

fn flatten_window_once(frame: &eframe::Frame) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_sys::Win32::UI::Shell::SetWindowSubclass;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    };
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::Relaxed) {
        return;
    }
    let Ok(h) = frame.window_handle() else { return };
    let RawWindowHandle::Win32(w) = h.as_raw() else { return };
    let hwnd = w.hwnd.get() as *mut std::ffi::c_void;
    unsafe {
        SetWindowSubclass(hwnd, Some(no_frame_proc), 1, 0);
        SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Invisible grips on the edges and corners, since the window has no Windows frame.
fn resize_handles(ui: &mut egui::Ui, r: Rect) {
    use egui::{CursorIcon as C, ResizeDirection as D};
    let (e, c) = (6.0, 14.0);
    let zones = [
        (Rect::from_min_max(Pos2::new(r.left() + c, r.top()), Pos2::new(r.right() - c, r.top() + e)), D::North, C::ResizeVertical),
        (Rect::from_min_max(Pos2::new(r.left() + c, r.bottom() - e), Pos2::new(r.right() - c, r.bottom())), D::South, C::ResizeVertical),
        (Rect::from_min_max(Pos2::new(r.left(), r.top() + c), Pos2::new(r.left() + e, r.bottom() - c)), D::West, C::ResizeHorizontal),
        (Rect::from_min_max(Pos2::new(r.right() - e, r.top() + c), Pos2::new(r.right(), r.bottom() - c)), D::East, C::ResizeHorizontal),
        (Rect::from_min_size(r.left_top(), Vec2::splat(c)), D::NorthWest, C::ResizeNwSe),
        (Rect::from_min_size(Pos2::new(r.right() - c, r.top()), Vec2::splat(c)), D::NorthEast, C::ResizeNeSw),
        (Rect::from_min_size(Pos2::new(r.left(), r.bottom() - c), Vec2::splat(c)), D::SouthWest, C::ResizeNeSw),
        (Rect::from_min_size(Pos2::new(r.right() - c, r.bottom() - c), Vec2::splat(c)), D::SouthEast, C::ResizeNwSe),
    ];
    for (i, (rect, dir, cursor)) in zones.into_iter().enumerate() {
        let resp = ui.interact(rect, egui::Id::new(("grip", i)), Sense::drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(cursor);
        }
        if resp.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
        }
    }
}

fn muted(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text.into()).size(size).color(MUTED)
}

impl eframe::App for Suit {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        flatten_window_once(frame);
        let ctx = ui.ctx().clone();
        self.pump();
        let now = ctx.input(|i| i.time);
        let pointer = ctx.pointer_hover_pos();

        // Plain square window: solid background and a 1 px outline.
        let full = ctx.content_rect();
        ui.painter().rect_filled(full, 0.0, BG);
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
        // Own title strip (no Windows frame): drag to move, minimise and close.
        let strip = Rect::from_min_size(ui.max_rect().min, Vec2::new(ui.max_rect().width(), 44.0));
        let drag = ui.interact(strip, egui::Id::new("drag") /* ok */, Sense::click_and_drag());
        if drag.drag_started_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(strip.shrink2(Vec2::new(32.0, 14.0)))
                .layout(Layout::right_to_left(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                if link(ui, "x", true).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if link(ui, "_", true).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
            },
        );
        ui.add_space(52.0);

        egui::Panel::bottom("footer")
            .frame(egui::Frame::new().inner_margin(egui::Margin { left: 72, right: 72, top: 16, bottom: 36 }))
            .show(ui, |ui| self.footer(ui, &ctx));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(egui::Margin { left: 72, right: 72, top: 6, bottom: 10 }))
            .show(ui, |ui| {
                // Header: folder glyph, name, tagline.
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(30.0, 24.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(
                        Rect::from_min_size(r.min + Vec2::new(1.0, 2.0), Vec2::new(12.0, 6.0)),
                        2.0,
                        INK,
                    );
                    p.rect_filled(
                        Rect::from_min_size(r.min + Vec2::new(1.0, 5.0), Vec2::new(28.0, 18.0)),
                        2.0,
                        INK,
                    );
                    p.line_segment(
                        [r.min + Vec2::new(1.0, 9.0), r.min + Vec2::new(29.0, 9.0)],
                        Stroke::new(1.2, BG),
                    );
                    ui.label(RichText::new("thermapptic suit").size(22.0));
                    ui.label(muted("# small tools for people who live in folders", 12.0));
                });
                ui.add_space(22.0);

                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let left = ui.cursor().left();
                    let tree_x = left + 8.0;
                    let content_x = tree_x + 30.0;
                    let top = ui.cursor().top() - 4.0;
                    let mut branches: Vec<f32> = Vec::new();
                    let mut actions: Vec<(usize, Action)> = Vec::new();

                    for i in 0..self.rows.len() {
                        let row_w = (ui.available_width() - (content_x - left)).max(300.0);
                        ui.horizontal(|ui| {
                            ui.add_space(content_x - left);
                            ui.allocate_ui(Vec2::new(row_w, 70.0), |ui| {
                                self.row_ui(ui, i, now, &mut actions);
                            });
                        });
                        branches.push(self.rows[i].branch_y);
                        ui.add_space(14.0);
                    }

                    let note_w = (ui.available_width() - (content_x - left) - 12.0).max(200.0);
                    let note = Rect::from_min_size(
                        Pos2::new(content_x, ui.cursor().top() + 4.0),
                        Vec2::new(note_w, 40.0),
                    );
                    ui.scope_builder(
                        egui::UiBuilder::new().max_rect(note).layout(Layout::top_down(Align::Min)),
                        |ui| {
                            ui.add(egui::Label::new(muted(
                                "# Portable: one exe, no installer. Programs go into a ThermappticSuit folder next to this exe, one subfolder each. Updates are checked at every start.",
                                12.0,
                            )));
                        },
                    );
                    ui.allocate_space(Vec2::new(1.0, 48.0));

                    // Branch lines: one vertical stem and equal 2 px branches to each program.
                    let p = ui.painter();
                    if let Some(&last) = branches.last() {
                        p.line_segment(
                            [Pos2::new(tree_x, top), Pos2::new(tree_x, last)],
                            Stroke::new(2.0, LINE),
                        );
                    }
                    for y in &branches {
                        p.line_segment(
                            [Pos2::new(tree_x, *y), Pos2::new(tree_x + 20.0, *y)],
                            Stroke::new(2.0, LINE),
                        );
                    }

                    for (i, a) in actions {
                        match a {
                            Action::Install => self.install(i, &ctx),
                            Action::Launch => self.launch(i),
                            Action::Auto(on) => self.set_auto(i, on),
                            Action::Folder => {
                                let d = self.app_dir(i);
                                let _ = std::fs::create_dir_all(&d);
                                let _ = std::process::Command::new("explorer").arg(d).spawn();
                            }
                        }
                    }
                });
            });
        });

        // One even 1 px outline, drawn inside the window edge so nothing is clipped.
        ui.painter().rect_stroke(full, 0.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
        resize_handles(ui, full);

        // Typewriter slogans start on hover and stay, like on the website.
        let mut animating = false;
        for r in &mut self.rows {
            if r.hover_since.is_none() && pointer.is_some_and(|p| r.rect.contains(p)) {
                r.hover_since = Some(now);
            }
            if let Some(t) = r.hover_since {
                if (now - t) * 45.0 < r.def.slogan.chars().count() as f64 {
                    animating = true;
                }
            }
        }
        if animating {
            ctx.request_repaint();
        }
    }
}

impl Suit {
    fn row_ui(&mut self, ui: &mut egui::Ui, i: usize, now: f64, actions: &mut Vec<(usize, Action)>) {
        let installed = self.state.apps.get(self.rows[i].def.name).cloned();
        let has_exe = self.exe_path(i).is_some();
        let update = self.update_available(i);
        let hovering = ui.ctx().pointer_hover_pos().is_some_and(|p| self.rows[i].rect.contains(p));
        let r = &mut self.rows[i];
        let area = ui.max_rect();

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.vertical(|ui| {
                ui.add_space(24.0);
                cbox(ui, &mut r.selected, "", true);
            });
            let (slot, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
            r.branch_y = slot.center().y;
            let isz = if r.def.name == "TheLastFolder" { 72.0 } else { 64.0 };
            // Painted, not placed, so the larger icon does not push the text column.
            egui::Image::new(&r.tex)
                .fit_to_exact_size(Vec2::splat(isz))
                .paint_at(ui, Rect::from_center_size(slot.center(), Vec2::splat(isz)));
            ui.add_space(8.0);

            let right_w = 214.0;
            let left_w = (ui.available_width() - right_w - 10.0).max(160.0);
            ui.allocate_ui_with_layout(Vec2::new(left_w, 66.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(left_w);
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new(format!("{}/", r.def.name)).size(19.0));
                let mut meta = match &r.latest {
                    Some(Ok(rel)) => format!("latest {} · {}", rel.tag, rel.date),
                    Some(Err(e)) => format!("# {e}"),
                    None => "# checking...".to_string(),
                };
                if let Some(inst) = &installed {
                    meta.push_str(&format!(" · installed {}", inst.tag));
                }
                ui.add(egui::Label::new(muted(meta, 12.0)).truncate());
                // Description until hovered, then the slogan types itself out and stays.
                let (text, col) = match r.hover_since {
                    Some(t) => {
                        let total = r.def.slogan.chars().count();
                        let n = (((now - t) * 45.0) as usize).min(total);
                        let typed: String = r.def.slogan.chars().take(n).collect();
                        let blink = (now * 2.0) as i64 % 2 == 0;
                        let cursor = n < total || (hovering && blink);
                        (if cursor { format!("{typed}▌") } else { typed }, INK)
                    }
                    None => (r.def.desc.to_string(), MUTED),
                };
                ui.add(egui::Label::new(RichText::new(text).size(12.0).color(col)).truncate());
            });

            // Right column: status line, links, autostart.
            ui.allocate_ui_with_layout(Vec2::new(right_w, 66.0), Layout::top_down(Align::Max), |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                match (&r.busy, &r.note) {
                    (Busy::Downloading(p), _) => {
                        ui.label(muted(format!("downloading {:>3.0}%", p * 100.0), 12.0));
                    }
                    (_, Some((n, err))) => {
                        let c = if *err { ERR } else { MUTED };
                        ui.add(egui::Label::new(RichText::new(format!("# {n}")).size(12.0).color(c)).truncate());
                    }
                    _ if update => {
                        ui.label(RichText::new("# update available").size(12.0));
                    }
                    _ => {
                        ui.label(muted(" ", 12.0));
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    let idle = !matches!(r.busy, Busy::Downloading(_));
                    if link(ui, "folder", idle).clicked() {
                        actions.push((i, Action::Folder));
                    }
                    if link(ui, "start", has_exe).clicked() {
                        actions.push((i, Action::Launch));
                    }
                    let can_get = idle && matches!(r.latest, Some(Ok(_)));
                    if update {
                        if link(ui, "update", can_get).clicked() {
                            actions.push((i, Action::Install));
                        }
                    } else if installed.is_none() && link(ui, "get", can_get).clicked() {
                        actions.push((i, Action::Install));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut a = r.auto;
                    if cbox(ui, &mut a, "autostart", has_exe).changed() {
                        actions.push((i, Action::Auto(a)));
                    }
                });
            });
        });
        r.rect = area;
    }

    fn footer(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let downloading = |r: &Row| matches!(r.busy, Busy::Downloading(_));
        let sel: Vec<usize> = (0..self.rows.len())
            .filter(|&i| {
                let r = &self.rows[i];
                r.selected && matches!(r.latest, Some(Ok(_))) && !downloading(r)
            })
            .collect();
        let upd: Vec<usize> = (0..self.rows.len())
            .filter(|&i| self.update_available(i) && !downloading(&self.rows[i]))
            .collect();
        let checking = self.rows.iter().any(|r| r.busy == Busy::Checking);
        let installed: Vec<usize> = (0..self.rows.len()).filter(|&i| self.exe_path(i).is_some()).collect();

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            let all_sel = self.rows.iter().all(|r| r.selected);
            if link(ui, if all_sel { "select none" } else { "select all" }, true).clicked() {
                for r in &mut self.rows {
                    r.selected = !all_sel;
                }
            }
            if link(ui, &format!("download selected ({})", sel.len()), !sel.is_empty()).clicked() {
                for i in &sel {
                    self.install(*i, ctx);
                }
            }
            if link(ui, &format!("update all ({})", upd.len()), !upd.is_empty()).clicked() {
                for i in &upd {
                    self.install(*i, ctx);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut all = !installed.is_empty() && installed.iter().all(|&i| self.rows[i].auto);
                let resp = cbox(ui, &mut all, "autostart all with windows", !installed.is_empty());
                if resp.changed() {
                    for &i in &installed {
                        self.set_auto(i, all);
                    }
                }
            });
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if link(ui, "main.github", true).clicked() {
                ctx.open_url(egui::OpenUrl::new_tab("https://github.com/Thermoptic"));
            }
            ui.add_space(8.0);
            if link(ui, "check for updates", !checking).clicked() {
                self.check_all(ctx);
            }
            ui.label(muted(self.status.clone(), 12.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(muted("# ThermAPPtic Suit by Thermoptic", 12.0));
            });
        });
    }
}
