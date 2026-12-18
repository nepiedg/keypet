use std::collections::{HashSet, VecDeque};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, FontFamily, FontId, Layout, Pos2, Rect, RichText, Stroke,
    StrokeKind, Vec2,
};

use crate::input::{start_input, InputEvent};
use crate::keys::{friendly_name, is_modifier, Keycode, ROWS};
use crate::overlay;
use crate::settings::{DisplayMode, Settings};
use crate::tray::{SystemTray, TrayAction};

pub const WINDOW_TITLE: &str = "KeyPet Overlay";

const CARD_BASE: (u8, u8, u8) = (19, 21, 35);
const KEY_DOWN: Color32 = Color32::from_rgb(111, 231, 221);
const TEXT: Color32 = Color32::from_rgb(244, 242, 255);
const MUTED: Color32 = Color32::from_rgb(137, 144, 168);
const TEAL: Color32 = Color32::from_rgb(111, 231, 221);
const BAR_HOLD: Duration = Duration::from_millis(1250);
const BAR_FADE: Duration = Duration::from_millis(360);

#[derive(Clone, Copy)]
struct BarBoxMetrics {
    key_size: f32,
    plus_size: f32,
    inner_gap: f32,
    box_pad: f32,
    box_gap: f32,
    min_width: f32,
}

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub settings: Settings,
    pub demo: bool,
    pub open_settings: bool,
}

pub struct KeyPetApp {
    settings: Settings,
    settings_open: bool,
    settings_dirty: bool,
    settings_changed_at: Instant,
    settings_status: String,

    input_events: Receiver<InputEvent>,
    tray: Option<SystemTray>,
    hardware_down: HashSet<Keycode>,
    demo_down: HashSet<Keycode>,

    last_key: Option<Keycode>,
    last_key_at: Option<Instant>,
    bar_history: VecDeque<Vec<Keycode>>,
    bar_held: HashSet<Keycode>,
    bar_combo: Vec<Keycode>,
    bar_last_active: Option<Instant>,

    started: Instant,
    last_tick: Instant,

    demo: bool,
    hidden: bool,
    hwnd: Option<isize>,
    last_requested_size: Vec2,
    mouse_passthrough_applied: bool,
    pending_placement: Option<Instant>,
    positioned_once: bool,
}

impl KeyPetApp {
    pub fn new(cc: &eframe::CreationContext<'_>, config: AppConfig) -> Self {
        install_ui_fonts(&cc.egui_ctx);

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = Color32::TRANSPARENT;
        visuals.window_fill = Color32::TRANSPARENT;
        visuals.extreme_bg_color = Color32::TRANSPARENT;
        visuals.override_text_color = Some(TEXT);
        visuals.selection.bg_fill = Color32::from_rgb(61, 121, 126);
        cc.egui_ctx.set_visuals(visuals);

        let mut style = (*cc.egui_ctx.style()).clone();
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.slider_width = 235.0;
        cc.egui_ctx.set_style(style);

        let (tx, input_events) = mpsc::channel();
        start_input(cc.egui_ctx.clone(), tx);
        let (tray, initial_status) = match SystemTray::new(&cc.egui_ctx) {
            Ok(tray) => (Some(tray), "修改会自动保存".to_owned()),
            Err(error) => (None, format!("系统托盘不可用：{error}")),
        };

        let now = Instant::now();
        let initial = if config.open_settings {
            Settings::settings_window_size()
        } else {
            config.settings.window_size()
        };
        let passthrough_initial = !config.open_settings && config.settings.click_through;
        let settings = config.settings.sanitized();
        Self {
            settings,
            settings_open: config.open_settings,
            settings_dirty: false,
            settings_changed_at: now,
            settings_status: initial_status,
            input_events,
            tray,
            hardware_down: HashSet::new(),
            demo_down: HashSet::new(),
            last_key: None,
            last_key_at: None,
            bar_history: VecDeque::new(),
            bar_held: HashSet::new(),
            bar_combo: Vec::new(),
            bar_last_active: None,
            started: now,
            last_tick: now,
            demo: config.demo,
            hidden: false,
            hwnd: None,
            last_requested_size: Vec2::new(initial[0], initial[1]),
            mouse_passthrough_applied: passthrough_initial,
            pending_placement: Some(now),
            positioned_once: false,
        }
    }

    fn tick(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.last_tick = now;

        while let Ok(event) = self.input_events.try_recv() {
            self.process_input_event(event, ctx, now);
        }
        let tray_actions = self
            .tray
            .as_ref()
            .map(SystemTray::drain_actions)
            .unwrap_or_default();
        for action in tray_actions {
            self.handle_tray_action(action, ctx);
        }
        if self.demo {
            self.tick_demo(now);
        }
        self.update_bar_state(now);
        self.sync_window(ctx, now);
        self.maybe_save(now);
    }

    fn process_input_event(&mut self, event: InputEvent, ctx: &egui::Context, now: Instant) {
        match event {
            InputEvent::Down(key) => {
                if !self.hardware_down.insert(key) {
                    return;
                }
                let consumed = self.handle_hotkey(key, ctx);
                if !self.demo && !consumed {
                    self.note_key_down(key, now);
                }
                self.update_bar_state(now);
            }
            InputEvent::Up(key) => {
                self.hardware_down.remove(&key);
                self.update_bar_state(now);
            }
        }
    }

    fn handle_hotkey(&mut self, key: Keycode, ctx: &egui::Context) -> bool {
        let ctrl = self.hardware_down.contains(&Keycode::LControl)
            || self.hardware_down.contains(&Keycode::RControl);
        let alt = self.hardware_down.contains(&Keycode::LAlt)
            || self.hardware_down.contains(&Keycode::RAlt);
        if !(ctrl && alt) {
            return false;
        }
        match key {
            Keycode::S => {
                self.toggle_settings(ctx);
                true
            }
            Keycode::B => {
                self.toggle_mode(ctx);
                true
            }
            Keycode::L => {
                self.toggle_click_through();
                true
            }
            Keycode::H => {
                if self.hidden {
                    self.show_overlay(ctx);
                } else {
                    self.hide_overlay(ctx);
                }
                true
            }
            Keycode::Left | Keycode::Right | Keycode::Up | Keycode::Down if !self.settings_open => {
                if let Some(hwnd) = self.hwnd {
                    let (dx, dy) = match key {
                        Keycode::Left => (-24, 0),
                        Keycode::Right => (24, 0),
                        Keycode::Up => (0, -24),
                        Keycode::Down => (0, 24),
                        _ => (0, 0),
                    };
                    overlay::move_by(hwnd, dx, dy);
                }
                true
            }
            Keycode::Q => {
                self.quit(ctx);
                true
            }
            _ => false,
        }
    }

    fn handle_tray_action(&mut self, action: TrayAction, ctx: &egui::Context) {
        match action {
            TrayAction::OpenSettings => self.open_settings(ctx),
            TrayAction::ToggleSettings => self.toggle_settings(ctx),
            TrayAction::ToggleMode => self.toggle_mode(ctx),
            TrayAction::ToggleClickThrough => self.toggle_click_through(),
            TrayAction::ToggleVisibility => {
                if self.hidden {
                    self.show_overlay(ctx);
                } else {
                    self.hide_overlay(ctx);
                }
            }
            TrayAction::Quit => self.quit(ctx),
        }
    }

    fn open_settings(&mut self, ctx: &egui::Context) {
        if self.hidden {
            self.show_overlay(ctx);
        }
        if !self.settings_open {
            self.toggle_settings(ctx);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn toggle_mode(&mut self, ctx: &egui::Context) {
        self.settings.mode = match self.settings.mode {
            DisplayMode::Keyboard => DisplayMode::Bar,
            DisplayMode::Bar => DisplayMode::Keyboard,
        };
        self.settings_open = false;
        self.mark_settings_dirty();
        self.request_placement(180);
        ctx.request_repaint();
    }

    fn toggle_click_through(&mut self) {
        self.settings.click_through = !self.settings.click_through;
        self.mark_settings_dirty();
    }

    fn quit(&mut self, ctx: &egui::Context) {
        let _ = self.settings.save();
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn hide_overlay(&mut self, ctx: &egui::Context) {
        self.hidden = true;
        if let Some(hwnd) = self.hwnd {
            overlay::hide_offscreen(hwnd);
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
    }

    fn show_overlay(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        self.request_placement(40);
    }

    fn toggle_settings(&mut self, ctx: &egui::Context) {
        if self.hidden {
            self.show_overlay(ctx);
        }
        self.settings_open = !self.settings_open;
        if self.settings_open {
            ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(false));
            self.mouse_passthrough_applied = false;
        }
        self.request_placement(180);
    }

    fn note_key_down(&mut self, key: Keycode, now: Instant) {
        self.last_key = Some(key);
        self.last_key_at = Some(now);
    }

    fn tick_demo(&mut self, now: Instant) {
        const FRAMES: &[&[Keycode]] = &[
            &[Keycode::H],
            &[Keycode::E],
            &[Keycode::L],
            &[Keycode::L],
            &[Keycode::O],
            &[Keycode::Space],
            &[Keycode::W],
            &[Keycode::O],
            &[Keycode::R],
            &[Keycode::L],
            &[Keycode::D],
            &[],
            &[Keycode::LShift, Keycode::Key1],
            &[Keycode::Space],
        ];
        const FRAME_MS: u64 = 380;
        const HOLD_MS: u64 = 290;
        let elapsed = now.duration_since(self.started).as_millis() as u64;
        let index = (elapsed / FRAME_MS) as usize % FRAMES.len();
        let phase = elapsed % FRAME_MS;
        let next: HashSet<Keycode> = if phase < HOLD_MS {
            FRAMES[index].iter().copied().collect()
        } else {
            HashSet::new()
        };
        let mut pressed: Vec<Keycode> = next.difference(&self.demo_down).copied().collect();
        // Process modifiers first so the non-modifier key is the visible last key.
        pressed.sort_by_key(|key| !is_modifier(*key));
        for key in pressed {
            self.note_key_down(key, now);
        }
        self.demo_down = next;
    }

    fn update_bar_state(&mut self, now: Instant) {
        if self.settings.mode != DisplayMode::Bar {
            self.bar_history.clear();
            self.bar_held.clear();
            self.bar_combo.clear();
            self.bar_last_active = None;
            return;
        }

        let active = if self.demo {
            &self.demo_down
        } else {
            &self.hardware_down
        };
        let ordered = ordered_bar_keys(active);
        let new_main_key = active
            .iter()
            .any(|key| !self.bar_held.contains(key) && !is_modifier(*key));
        if !ordered.is_empty() {
            self.bar_combo = ordered;
            self.bar_last_active = Some(now);
        } else {
            self.bar_combo.clear();
            if self
                .bar_last_active
                .is_some_and(|at| now.duration_since(at) >= BAR_HOLD + BAR_FADE)
            {
                self.bar_history.clear();
                self.bar_last_active = None;
            }
        }

        if new_main_key && !self.bar_combo.is_empty() {
            self.bar_history.push_back(self.bar_combo.clone());
            let cap = self.settings.bar_max_keys.clamp(1, 8);
            while self.bar_history.len() > cap {
                self.bar_history.pop_front();
            }
        }
        self.bar_held = active.clone();
    }

    fn bar_alpha(&self) -> f32 {
        if self.bar_history.is_empty() && self.bar_combo.is_empty() {
            return 0.0;
        }
        let Some(last_active) = self.bar_last_active else {
            return 0.0;
        };
        bar_visibility_alpha(self.last_tick.saturating_duration_since(last_active))
    }

    fn bar_display_tokens(&self) -> Vec<&[Keycode]> {
        let cap = self.settings.bar_max_keys.clamp(1, 8);
        collect_bar_tokens(&self.bar_history, &self.bar_combo, cap)
    }

    fn request_placement(&mut self, delay_ms: u64) {
        self.pending_placement = Some(Instant::now() + Duration::from_millis(delay_ms));
    }

    fn sync_window(&mut self, ctx: &egui::Context, now: Instant) {
        if self.hwnd.is_none() {
            self.hwnd = overlay::find(WINDOW_TITLE);
            if self.hwnd.is_some() {
                self.request_placement(40);
            }
        }

        let target = if self.settings_open {
            let [width, height] = Settings::settings_window_size();
            Vec2::new(width, height)
        } else {
            let [width, height] = self.settings.window_size();
            Vec2::new(width, height)
        };
        if (target - self.last_requested_size).length_sq() > 0.25 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(target));
            self.last_requested_size = target;
            self.request_placement(170);
        }

        let want_passthrough = !self.settings_open && self.settings.click_through;
        if want_passthrough != self.mouse_passthrough_applied {
            ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(want_passthrough));
            self.mouse_passthrough_applied = want_passthrough;
            self.request_placement(70);
        }

        if self
            .pending_placement
            .is_some_and(|deadline| now >= deadline)
        {
            self.place_window();
            self.pending_placement = None;
        }
    }

    fn place_window(&mut self) {
        let Some(hwnd) = self.hwnd else {
            return;
        };
        if self.settings_open {
            overlay::place_center(hwnd);
        } else {
            match self.settings.mode {
                DisplayMode::Keyboard => overlay::place_bottom_right(hwnd, 24, 28),
                DisplayMode::Bar => overlay::place_bottom_center(hwnd, 10),
            }
        }
        self.positioned_once = true;
    }

    fn mark_settings_dirty(&mut self) {
        self.settings_dirty = true;
        self.settings_changed_at = Instant::now();
        self.settings_status = "正在保存...".to_owned();
    }

    fn maybe_save(&mut self, now: Instant) {
        if !self.settings_dirty
            || now.duration_since(self.settings_changed_at) < Duration::from_millis(280)
        {
            return;
        }
        match self.settings.save() {
            Ok(()) => self.settings_status = "已保存".to_owned(),
            Err(error) => self.settings_status = format!("保存失败：{error}"),
        }
        self.settings_dirty = false;
    }
}

impl KeyPetApp {
    fn paint(&mut self, ctx: &egui::Context) {
        if self.settings_open {
            self.paint_settings(ctx);
            return;
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::TRANSPARENT))
            .show(ctx, |ui| {
                let area = ui.max_rect();
                let painter = ui.painter().clone();
                match self.settings.mode {
                    DisplayMode::Keyboard => self.paint_keyboard_mode(&painter, area),
                    DisplayMode::Bar => self.paint_bar_mode(&painter, area),
                }

                if !self.mouse_passthrough_applied && self.settings.mode == DisplayMode::Keyboard {
                    let response = ui.interact(
                        area,
                        egui::Id::new("keypet-drag-handle"),
                        egui::Sense::drag(),
                    );
                    let response = response.on_hover_cursor(egui::CursorIcon::Grab);
                    if response.dragged() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                }
            });
    }

    fn paint_card(&self, painter: &egui::Painter, card: Rect, radius: f32) {
        for i in 0..4 {
            let grow = 5.0 + i as f32 * 3.0;
            let alpha = (24 - i * 5) as u8;
            painter.rect_filled(
                card.expand(grow),
                radius + grow,
                Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
            );
        }
        // Settings need a readable backdrop; the keyboard and bar overlays stay transparent.
        let alpha = 244u8;
        painter.rect_filled(
            card,
            radius,
            Color32::from_rgba_unmultiplied(CARD_BASE.0, CARD_BASE.1, CARD_BASE.2, alpha),
        );
        painter.rect_stroke(
            card,
            radius,
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(
                    255,
                    255,
                    255,
                    (20.0 * self.settings.opacity) as u8,
                ),
            ),
            StrokeKind::Inside,
        );
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(card.left() + 18.0, card.top() + 6.0),
                Pos2::new(card.right() - 18.0, card.top() + 7.0),
            ),
            1.0,
            Color32::from_rgba_unmultiplied(111, 231, 221, 30),
        );
    }

    fn paint_keyboard_mode(&self, painter: &egui::Painter, area: Rect) {
        let keyboard = Rect::from_center_size(
            area.center(),
            Vec2::new(
                (area.width() - 20.0).max(1.0),
                (area.height() - 24.0).max(1.0),
            ),
        );
        self.paint_mini_keyboard(painter, keyboard);
    }

    fn paint_mini_keyboard(&self, painter: &egui::Painter, rect: Rect) {
        let gap = 2.2_f32;
        let unit = (rect.width() - gap) / 15.0;
        let key_h = ((rect.height() - gap * 4.0) / 5.0).max(11.0);
        let down = if self.demo {
            &self.demo_down
        } else {
            &self.hardware_down
        };
        let opacity = self.settings.opacity;
        let deck = rect.expand2(Vec2::new(8.0, 7.0));
        painter.rect_filled(
            deck.translate(Vec2::new(0.0, 3.0)),
            11.0,
            Color32::from_rgba_unmultiplied(64, 91, 130, 46),
        );
        painter.rect_filled(
            deck,
            10.0,
            Color32::from_rgba_unmultiplied(
                229,
                237,
                249,
                (222.0 * opacity).clamp(122.0, 228.0) as u8,
            ),
        );
        painter.rect_stroke(
            deck,
            10.0,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 192)),
            StrokeKind::Inside,
        );

        for (row_index, row) in ROWS.iter().enumerate() {
            let mut x = rect.left();
            let y = rect.top() + row_index as f32 * (key_h + gap);
            for key in row.iter() {
                let w = key.width * unit - gap;
                let key_rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, key_h));
                let is_down = key.code.is_some_and(|code| down.contains(&code));
                let is_last = key.code.is_some_and(|code| Some(code) == self.last_key);
                painter.rect_filled(
                    key_rect.translate(Vec2::new(0.0, 1.6)),
                    3.4,
                    Color32::from_rgba_unmultiplied(104, 127, 162, 54),
                );
                let face_rect = key_rect.translate(Vec2::new(0.0, if is_down { 0.9 } else { 0.0 }));
                if is_last
                    && self
                        .last_key_at
                        .is_some_and(|at| at.elapsed().as_secs_f32() < 0.34)
                {
                    painter.rect_filled(
                        face_rect.expand(1.8),
                        4.5,
                        Color32::from_rgba_unmultiplied(111, 231, 221, 66),
                    );
                }
                let face = if is_down {
                    KEY_DOWN
                } else if key.code.is_none() {
                    Color32::from_rgb(226, 232, 243)
                } else {
                    Color32::from_rgb(252, 253, 255)
                };
                let face_alpha = if is_down {
                    (0.98 * opacity + 0.14).clamp(0.74, 0.98)
                } else {
                    (0.99 * opacity + 0.10).clamp(0.62, 0.98)
                };
                painter.rect_filled(face_rect, 3.2, with_alpha(face, face_alpha));
                painter.rect_stroke(
                    face_rect,
                    3.2,
                    Stroke::new(
                        0.75_f32,
                        if is_down {
                            Color32::from_rgba_unmultiplied(28, 143, 141, 215)
                        } else {
                            Color32::from_rgba_unmultiplied(
                                160,
                                177,
                                204,
                                (154.0 * opacity).max(92.0) as u8,
                            )
                        },
                    ),
                    StrokeKind::Inside,
                );
                text(
                    painter,
                    face_rect.center(),
                    key.label,
                    if key.label.len() <= 1 { 7.4 } else { 6.3 },
                    if is_down {
                        Color32::from_rgb(18, 70, 76)
                    } else {
                        Color32::from_rgb(65, 79, 109)
                    },
                    Align2::CENTER_CENTER,
                );
                x += key.width * unit;
            }
        }
    }

    fn paint_bar_mode(&self, painter: &egui::Painter, area: Rect) {
        let fade = self.bar_alpha();
        let tokens = self.bar_display_tokens();
        if fade <= 0.01 || tokens.is_empty() {
            return;
        }

        let base_metrics = BarBoxMetrics {
            key_size: 20.0,
            plus_size: 15.0,
            inner_gap: 6.5,
            box_pad: 15.0,
            box_gap: 8.0,
            min_width: 42.0,
        };
        let available_width = (area.width() - 24.0).max(base_metrics.min_width);
        let mut first = 0;
        while first + 1 < tokens.len()
            && bar_boxes_width(painter, &tokens[first..], base_metrics) > available_width
        {
            first += 1;
        }
        let visible = &tokens[first..];
        let base_width = bar_boxes_width(painter, visible, base_metrics);
        let scale = (available_width / base_width.max(1.0)).min(1.0);
        let metrics = BarBoxMetrics {
            key_size: base_metrics.key_size * scale,
            plus_size: base_metrics.plus_size * scale,
            inner_gap: base_metrics.inner_gap * scale,
            box_pad: base_metrics.box_pad * scale,
            box_gap: base_metrics.box_gap * scale,
            min_width: base_metrics.min_width * scale,
        };
        let plus_width = measured_text_width(painter, "+", metrics.plus_size);
        let box_widths: Vec<f32> = visible
            .iter()
            .map(|token| bar_box_width(painter, token, metrics))
            .collect();
        let total_width = box_widths.iter().sum::<f32>()
            + visible.len().saturating_sub(1) as f32 * metrics.box_gap;
        let mut box_left = area.center().x - total_width * 0.5;
        let box_height = 46.0_f32;

        for (token_index, (token, box_width)) in visible.iter().zip(box_widths.iter()).enumerate() {
            let is_latest_token = token_index + 1 == visible.len();
            let box_rect = Rect::from_min_size(
                Pos2::new(box_left, area.center().y - box_height * 0.5),
                Vec2::new(*box_width, box_height),
            );
            let box_alpha =
                (242.0 * self.settings.opacity * fade * if is_latest_token { 1.0 } else { 0.82 })
                    .clamp(0.0, 255.0) as u8;

            for layer in 0..2 {
                let expand = 1.0 + layer as f32 * 2.0;
                painter.rect_filled(
                    box_rect.expand(expand).translate(Vec2::new(0.0, 1.2)),
                    15.0 + expand,
                    Color32::from_rgba_unmultiplied(
                        0,
                        0,
                        0,
                        ((24 - layer * 7) as f32 * fade) as u8,
                    ),
                );
            }
            painter.rect_filled(
                box_rect,
                15.0,
                Color32::from_rgba_unmultiplied(
                    if is_latest_token { 20 } else { 27 },
                    if is_latest_token { 23 } else { 31 },
                    if is_latest_token { 38 } else { 48 },
                    box_alpha,
                ),
            );
            painter.rect_stroke(
                box_rect,
                15.0,
                Stroke::new(
                    1.0_f32,
                    if is_latest_token {
                        Color32::from_rgba_unmultiplied(
                            111,
                            231,
                            221,
                            (108.0 * self.settings.opacity * fade) as u8,
                        )
                    } else {
                        Color32::from_rgba_unmultiplied(
                            190,
                            202,
                            228,
                            (34.0 * self.settings.opacity * fade) as u8,
                        )
                    },
                ),
                StrokeKind::Inside,
            );

            let labels: Vec<&str> = token.iter().map(|key| bar_key_label(*key)).collect();
            let label_widths: Vec<f32> = labels
                .iter()
                .map(|label| measured_text_width(painter, label, metrics.key_size))
                .collect();
            let token_width = bar_token_width(painter, token, metrics);
            let mut x = box_rect.center().x - token_width * 0.5;
            for (index, (key, label)) in token.iter().zip(labels.iter()).enumerate() {
                let color = if is_modifier(*key) {
                    if is_latest_token {
                        Color32::from_rgb(187, 199, 224)
                    } else {
                        Color32::from_rgb(139, 150, 176)
                    }
                } else if is_latest_token {
                    TEXT
                } else {
                    Color32::from_rgb(190, 200, 221)
                };
                text(
                    painter,
                    Pos2::new(x, box_rect.center().y),
                    label,
                    metrics.key_size,
                    with_alpha(color, fade),
                    Align2::LEFT_CENTER,
                );
                x += label_widths[index];
                if index + 1 < token.len() {
                    x += metrics.inner_gap;
                    text(
                        painter,
                        Pos2::new(x + plus_width * 0.5, box_rect.center().y),
                        "+",
                        metrics.plus_size,
                        with_alpha(TEAL, fade * if is_latest_token { 0.95 } else { 0.55 }),
                        Align2::CENTER_CENTER,
                    );
                    x += plus_width + metrics.inner_gap;
                }
            }
            box_left += box_width + metrics.box_gap;
        }
    }
}

impl KeyPetApp {
    fn paint_settings(&mut self, ctx: &egui::Context) {
        let mut draft = self.settings.clone();
        let mut close = false;
        let mut reset = false;
        let config_path = Settings::config_path_display();
        let status = self.settings_status.clone();

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::TRANSPARENT))
            .show(ctx, |ui| {
                let area = ui.max_rect();
                let card = area.shrink(6.0);
                let painter = ui.painter().clone();
                self.paint_card(&painter, card, 24.0);
                let inner = card.shrink2(Vec2::new(22.0, 17.0));
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                    ui.set_width(inner.width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new("KeyPet 设置").size(21.0).strong());
                            ui.label(
                                RichText::new("紧凑、透明、完全本地运行的按键显示工具")
                                    .size(10.0)
                                    .color(MUTED),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("应用并关闭").clicked() {
                                close = true;
                            }
                        });
                    });
                    ui.add_space(5.0);
                    ui.separator();
                    ui.label(RichText::new("显示模式").size(9.0).color(MUTED));
                    ui.horizontal(|ui| {
                        for mode in DisplayMode::ALL {
                            if ui
                                .selectable_label(draft.mode == mode, RichText::new(mode.label()).size(12.5).color(if draft.mode == mode { Color32::from_rgb(20, 46, 54) } else { TEXT }))
                                .clicked()
                            {
                                draft.mode = mode;
                            }
                        }
                    });
                    ui.label(
                        RichText::new("点击“应用并关闭”后切换模式并调整窗口。")
                            .size(9.5)
                            .color(MUTED),
                    );
                    ui.add_space(4.0);
                    ui.separator();

                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            Vec2::new(212.0, 96.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.spacing_mut().slider_width = 142.0;
                                ui.label(RichText::new("外观").size(9.0).color(MUTED));
                                ui.add(
                                    egui::Slider::new(&mut draft.opacity, 0.45..=1.0)
                                        .custom_formatter(|value, _| {
                                            format!("{:.0}%", value * 100.0)
                                        })
                                        .text("透明度"),
                                );
                                ui.label(
                                    RichText::new("透明键盘始终显示白色 60% 小键盘。")
                                        .size(9.0)
                                        .color(MUTED),
                                );
                                ui.label(
                                    RichText::new("弹幕模式会自动隐藏，并仅保留最近按键。")
                                        .size(9.0)
                                        .color(MUTED),
                                );
                            },
                        );
                        ui.add_space(12.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(222.0, 96.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.label(RichText::new("行为").size(9.0).color(MUTED));
                                ui.checkbox(
                                    &mut draft.click_through,
                                    RichText::new("鼠标穿透（不挡桌面）").size(12.0).color(TEXT),
                                );
                                ui.add_enabled_ui(draft.mode == DisplayMode::Bar, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("每行最多")
                                                .size(9.0)
                                                .color(MUTED),
                                        );
                                        ui.spacing_mut().slider_width = 58.0;
                                        ui.add(
                                            egui::Slider::new(&mut draft.bar_max_keys, 1..=8)
                                                .custom_formatter(|value, _| {
                                                    format!("{} 个", value as usize)
                                                }),
                                        );
                                    });
                                });
                                ui.label(
                                    RichText::new(
                                        "按 Ctrl+Alt+L 切换；关闭穿透后可拖动键盘。",
                                    )
                                    .size(9.0)
                                    .color(MUTED),
                                );
                            },
                        );
                    });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.label(RichText::new("快捷键").size(9.0).color(MUTED));
                    ui.label(
                        RichText::new(
                            "Ctrl+Alt+S 设置   Ctrl+Alt+B 键盘/弹幕   Ctrl+Alt+L 鼠标   Ctrl+Alt+H 隐藏   Ctrl+Alt+Q 退出",
                        )
                        .size(9.5)
                        .color(TEXT),
                    );
                    ui.label(
                        RichText::new("系统托盘：左键打开设置，右键切换模式、穿透、显示或退出")
                            .size(9.0)
                            .color(MUTED),
                    );
                    ui.label(
                        RichText::new(format!("配置文件：{config_path}"))
                            .family(FontFamily::Monospace)
                            .size(8.5)
                            .color(MUTED),
                    );
                    ui.add_space(7.0);
                    ui.horizontal(|ui| {
                        if ui.button("恢复默认").clicked() {
                            reset = true;
                        }
                        ui.label(RichText::new(status).size(9.0).color(MUTED));
                    });
                });
            });

        if reset {
            draft = Settings::default();
        }
        if draft != self.settings {
            self.settings = draft.sanitized();
            self.mark_settings_dirty();
        }
        if close {
            self.settings_open = false;
            self.mark_settings_dirty();
            match self.settings.save() {
                Ok(()) => self.settings_status = "已保存".to_owned(),
                Err(error) => self.settings_status = format!("保存失败：{error}"),
            }
            self.settings_dirty = false;
            self.request_placement(180);
        }
    }
}

impl eframe::App for KeyPetApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Fully transparent framebuffer clear so the window has no overall dark box.
        [0.0, 0.0, 0.0, 0.0]
    }
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
        self.paint(ctx);

        let keycap_busy = self.settings.mode == DisplayMode::Keyboard
            && self
                .last_key_at
                .is_some_and(|at| at.elapsed() < Duration::from_millis(360));
        let bar_busy = self.settings.mode == DisplayMode::Bar && self.bar_alpha() > 0.0;
        if self.settings_open {
            ctx.request_repaint_after(Duration::from_millis(120));
        } else if bar_busy || keycap_busy {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self.settings.save();
    }
}

fn ordered_bar_keys(active: &HashSet<Keycode>) -> Vec<Keycode> {
    let mut keys: Vec<Keycode> = active.iter().copied().collect();
    keys.sort_by_key(|key| (bar_key_rank(*key), key.0));
    let mut seen = HashSet::new();
    keys.retain(|key| seen.insert(bar_key_label(*key)));
    keys
}

fn bar_key_rank(key: Keycode) -> u8 {
    match key {
        Keycode::LControl | Keycode::RControl => 0,
        Keycode::LShift | Keycode::RShift => 1,
        Keycode::LAlt | Keycode::RAlt | Keycode::LOption | Keycode::ROption => 2,
        _ if is_modifier(key) => 3,
        _ => 4,
    }
}

fn bar_key_label(key: Keycode) -> &'static str {
    match key {
        Keycode::LControl | Keycode::RControl => "Ctrl",
        Keycode::LShift | Keycode::RShift => "Shift",
        Keycode::LAlt | Keycode::RAlt | Keycode::LOption | Keycode::ROption => "Alt",
        Keycode::LMeta | Keycode::RMeta => "Win",
        Keycode::Space => "Space",
        Keycode::Enter => "Enter",
        Keycode::Backspace => "Backspace",
        Keycode::Escape => "Esc",
        Keycode::Tab => "Tab",
        Keycode::CapsLock => "Caps Lock",
        Keycode::Delete => "Delete",
        Keycode::Insert => "Insert",
        Keycode::PageUp => "Page Up",
        Keycode::PageDown => "Page Down",
        Keycode::Up => "↑",
        Keycode::Down => "↓",
        Keycode::Left => "←",
        Keycode::Right => "→",
        _ => friendly_name(key),
    }
}

fn text(
    painter: &egui::Painter,
    pos: Pos2,
    value: impl ToString,
    size: f32,
    color: Color32,
    anchor: Align2,
) -> Rect {
    painter.text(
        pos,
        anchor,
        value,
        FontId::new(size, FontFamily::Proportional),
        color,
    )
}

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (color.a() as f32 * alpha.clamp(0.0, 1.0)) as u8,
    )
}

fn bar_visibility_alpha(elapsed: Duration) -> f32 {
    if elapsed <= BAR_HOLD {
        1.0
    } else if elapsed >= BAR_HOLD + BAR_FADE {
        0.0
    } else {
        let fade_elapsed = elapsed - BAR_HOLD;
        1.0 - fade_elapsed.as_secs_f32() / BAR_FADE.as_secs_f32()
    }
}

fn collect_bar_tokens<'a>(
    history: &'a VecDeque<Vec<Keycode>>,
    live: &'a [Keycode],
    cap: usize,
) -> Vec<&'a [Keycode]> {
    let mut tokens: Vec<&[Keycode]> = history.iter().map(Vec::as_slice).collect();
    let live_is_only_modifiers = !live.is_empty() && live.iter().all(|key| is_modifier(*key));
    let duplicates_last = history.back().is_some_and(|last| last.as_slice() == live);
    if !live.is_empty() && !duplicates_last && (!live_is_only_modifiers || history.is_empty()) {
        tokens.push(live);
    }
    let cap = cap.clamp(1, 8);
    let start = tokens.len().saturating_sub(cap);
    tokens[start..].to_vec()
}

fn measured_text_width(painter: &egui::Painter, value: &str, size: f32) -> f32 {
    painter
        .layout_no_wrap(
            value.to_owned(),
            FontId::new(size, FontFamily::Proportional),
            Color32::WHITE,
        )
        .size()
        .x
}

fn bar_token_width(painter: &egui::Painter, token: &[Keycode], metrics: BarBoxMetrics) -> f32 {
    let labels_width: f32 = token
        .iter()
        .map(|key| measured_text_width(painter, bar_key_label(*key), metrics.key_size))
        .sum();
    labels_width
        + token.len().saturating_sub(1) as f32
            * (measured_text_width(painter, "+", metrics.plus_size) + metrics.inner_gap * 2.0)
}

fn bar_box_width(painter: &egui::Painter, token: &[Keycode], metrics: BarBoxMetrics) -> f32 {
    (bar_token_width(painter, token, metrics) + metrics.box_pad * 2.0).max(metrics.min_width)
}

fn bar_boxes_width(painter: &egui::Painter, tokens: &[&[Keycode]], metrics: BarBoxMetrics) -> f32 {
    let width: f32 = tokens
        .iter()
        .map(|token| bar_box_width(painter, token, metrics))
        .sum();
    width + tokens.len().saturating_sub(1) as f32 * metrics.box_gap
}

fn install_ui_fonts(ctx: &egui::Context) {
    let candidates = [
        ("C:\\Windows\\Fonts\\msyh.ttc", 0),
        ("C:\\Windows\\Fonts\\msyhbd.ttc", 0),
        ("C:\\Windows\\Fonts\\simhei.ttf", 0),
        ("/System/Library/Fonts/PingFang.ttc", 0),
        ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
        ("/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc", 0),
    ];
    for (path, index) in candidates {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let mut fonts = egui::FontDefinitions::default();
        let name = "keypet-cjk".to_owned();
        let mut data = egui::FontData::from_owned(bytes);
        data.index = index;
        fonts.font_data.insert(name.clone(), Arc::new(data));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, name.clone());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push(name);
        ctx.set_fonts(fonts);
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_combo_orders_modifiers_and_deduplicates_them() {
        let active: HashSet<Keycode> = [
            Keycode::C,
            Keycode::RAlt,
            Keycode::RShift,
            Keycode::LControl,
            Keycode::RControl,
        ]
        .into_iter()
        .collect();
        assert_eq!(
            ordered_bar_keys(&active),
            vec![
                Keycode::LControl,
                Keycode::RShift,
                Keycode::RAlt,
                Keycode::C
            ]
        );
    }

    #[test]
    fn bar_labels_are_readable() {
        assert_eq!(bar_key_label(Keycode::RControl), "Ctrl");
        assert_eq!(bar_key_label(Keycode::Key1), "1");
        assert_eq!(bar_key_label(Keycode::Space), "Space");
        assert_eq!(bar_key_label(Keycode::Backspace), "Backspace");
    }

    #[test]
    fn bar_combo_stays_then_fades_out() {
        assert_eq!(bar_visibility_alpha(Duration::ZERO), 1.0);
        assert_eq!(bar_visibility_alpha(BAR_HOLD), 1.0);
        let midpoint = BAR_HOLD + BAR_FADE / 2;
        assert!((bar_visibility_alpha(midpoint) - 0.5).abs() < 0.01);
        assert_eq!(bar_visibility_alpha(BAR_HOLD + BAR_FADE), 0.0);
    }

    #[test]
    fn bar_keeps_only_the_latest_five_tokens() {
        let history: VecDeque<Vec<Keycode>> = [
            Keycode::H,
            Keycode::E,
            Keycode::L,
            Keycode::L,
            Keycode::O,
            Keycode::W,
        ]
        .into_iter()
        .map(|key| vec![key])
        .collect();
        let one = [Keycode::Key1];
        let shift = [Keycode::LShift];
        assert_eq!(
            collect_bar_tokens(&history, &one, 5),
            vec![
                &[Keycode::L],
                &[Keycode::L],
                &[Keycode::O],
                &[Keycode::W],
                &[Keycode::Key1]
            ]
        );
        assert_eq!(
            collect_bar_tokens(&history, &shift, 5),
            vec![
                &[Keycode::E],
                &[Keycode::L],
                &[Keycode::L],
                &[Keycode::O],
                &[Keycode::W]
            ]
        );
    }
}
