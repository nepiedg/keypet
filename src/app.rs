use std::collections::{HashSet, VecDeque};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, FontFamily, FontId, Layout, Pos2, Rect, RichText, Shape, Stroke,
    StrokeKind, Vec2,
};

use crate::input::{start_input, InputEvent};
use crate::keys::{friendly_name, is_modifier, Keycode, ROWS};
use crate::overlay;
use crate::settings::{DisplayMode, Settings};

pub const WINDOW_TITLE: &str = "KeyPet Overlay";

const CARD_BASE: (u8, u8, u8) = (19, 21, 35);
const KEY_DOWN: Color32 = Color32::from_rgb(111, 231, 221);
const TEXT: Color32 = Color32::from_rgb(244, 242, 255);
const MUTED: Color32 = Color32::from_rgb(137, 144, 168);
const TEAL: Color32 = Color32::from_rgb(111, 231, 221);
const PINK: Color32 = Color32::from_rgb(255, 143, 163);
const YELLOW: Color32 = Color32::from_rgb(255, 213, 128);
const CREAM: Color32 = Color32::from_rgb(255, 232, 199);
const FUR: Color32 = Color32::from_rgb(246, 168, 95);
const FUR_LIGHT: Color32 = Color32::from_rgb(255, 204, 137);
const INK: Color32 = Color32::from_rgb(74, 45, 54);
const BAR_HOLD: Duration = Duration::from_millis(1250);
const BAR_FADE: Duration = Duration::from_millis(360);

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub settings: Settings,
    pub demo: bool,
    pub open_settings: bool,
}

struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: f32,
    max_life: f32,
    size: f32,
    color: Color32,
    seed: u32,
}

pub struct KeyPetApp {
    settings: Settings,
    settings_open: bool,
    settings_dirty: bool,
    settings_changed_at: Instant,
    settings_status: String,

    input_events: Receiver<InputEvent>,
    hardware_down: HashSet<Keycode>,
    demo_down: HashSet<Keycode>,

    history: VecDeque<Keycode>,
    last_key: Option<Keycode>,
    last_key_at: Option<Instant>,
    bar_history: VecDeque<Vec<Keycode>>,
    bar_held: HashSet<Keycode>,
    bar_combo: Vec<Keycode>,
    bar_last_active: Option<Instant>,
    key_count: u64,
    particles: Vec<Particle>,

    started: Instant,
    last_tick: Instant,
    bounce_y: f32,
    bounce_velocity: f32,
    rng_state: u64,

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
            settings_status: "修改会自动保存".to_owned(),
            input_events,
            hardware_down: HashSet::new(),
            demo_down: HashSet::new(),
            history: VecDeque::new(),
            last_key: None,
            last_key_at: None,
            bar_history: VecDeque::new(),
            bar_held: HashSet::new(),
            bar_combo: Vec::new(),
            bar_last_active: None,
            key_count: 0,
            particles: Vec::new(),
            started: now,
            last_tick: now,
            bounce_y: 0.0,
            bounce_velocity: 0.0,
            rng_state: 0xC0FF_EE12_3456_789A,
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
        let dt = (now - self.last_tick).as_secs_f32().min(0.05);
        self.last_tick = now;

        while let Ok(event) = self.input_events.try_recv() {
            self.process_input_event(event, ctx, now);
        }
        if self.demo {
            self.tick_demo(now);
        }
        self.update_bar_state(now);
        self.animate(dt);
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
                self.settings.mode = match self.settings.mode {
                    DisplayMode::Pet => DisplayMode::Bar,
                    DisplayMode::Bar => DisplayMode::Pet,
                };
                self.settings_open = false;
                self.mark_settings_dirty();
                self.request_placement(180);
                true
            }
            Keycode::L => {
                self.settings.click_through = !self.settings.click_through;
                self.mark_settings_dirty();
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
                let _ = self.settings.save();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                true
            }
            _ => false,
        }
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
        self.key_count = self.key_count.saturating_add(1);
        if self.settings.show_modifiers || !is_modifier(key) {
            self.history.push_back(key);
            while self.history.len() > 64 {
                self.history.pop_front();
            }
        }
        self.bounce_velocity = -205.0;
        if self.settings.animate {
            self.spawn_particles(key);
        }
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

    fn animate(&mut self, dt: f32) {
        if !self.settings.animate {
            self.bounce_y = 0.0;
            self.bounce_velocity = 0.0;
            self.particles.clear();
            return;
        }
        self.bounce_velocity += -self.bounce_y * 190.0 * dt;
        self.bounce_velocity *= (-8.0 * dt).exp();
        self.bounce_y += self.bounce_velocity * dt;
        if self.bounce_y.abs() < 0.03 && self.bounce_velocity.abs() < 0.5 {
            self.bounce_y = 0.0;
            self.bounce_velocity = 0.0;
        }

        for particle in &mut self.particles {
            particle.life -= dt;
            particle.x += particle.vx * dt;
            particle.y += particle.vy * dt;
            particle.vy += 90.0 * dt;
            particle.vx *= (-0.8 * dt).exp();
        }
        self.particles.retain(|particle| particle.life > 0.0);
    }

    fn next_random(&mut self) -> f32 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.rng_state >> 40) as u32 as f32) / (1u32 << 24) as f32
    }

    fn spawn_particles(&mut self, key: Keycode) {
        let color = match key {
            Keycode::Space | Keycode::Enter => YELLOW,
            Keycode::LShift | Keycode::RShift | Keycode::LControl | Keycode::RControl => PINK,
            _ => TEAL,
        };
        for _ in 0..7 {
            let angle = -1.35 + self.next_random() * 2.7;
            let speed = 45.0 + self.next_random() * 105.0;
            let life = 0.45 + self.next_random() * 0.55;
            let size = 2.0 + self.next_random() * 3.0;
            let seed = self.rng_state as u32;
            let x = self.next_random() * 80.0 - 40.0;

            self.particles.push(Particle {
                x,
                y: -65.0,
                vx: angle.cos() * speed,
                vy: angle.sin() * speed - 35.0,
                life,
                max_life: life,
                size,
                color,
                seed,
            });
        }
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
                DisplayMode::Pet => overlay::place_bottom_right(hwnd, 28, 56),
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

    fn displayed_history(&self) -> Vec<Keycode> {
        self.history
            .iter()
            .copied()
            .filter(|key| self.settings.show_modifiers || !is_modifier(*key))
            .collect()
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
                    DisplayMode::Pet => self.paint_pet_mode(&painter, area),
                    DisplayMode::Bar => self.paint_bar_mode(&painter, area),
                }

                if !self.mouse_passthrough_applied && self.settings.mode == DisplayMode::Pet {
                    let card = area.shrink(6.0);
                    let (set_button, hide_button) = pet_action_rects(card);
                    if ui
                        .interact(
                            set_button,
                            egui::Id::new("keypet-settings-button"),
                            egui::Sense::click(),
                        )
                        .clicked()
                    {
                        self.toggle_settings(ctx);
                    }
                    if ui
                        .interact(
                            hide_button,
                            egui::Id::new("keypet-hide-button"),
                            egui::Sense::click(),
                        )
                        .clicked()
                    {
                        self.hide_overlay(ctx);
                    }

                    let handle = Rect::from_min_max(
                        card.min + Vec2::new(14.0, 14.0),
                        Pos2::new(card.right() - 92.0, card.bottom() - 12.0),
                    );
                    let response = ui.interact(
                        handle,
                        egui::Id::new("keypet-drag-handle"),
                        egui::Sense::drag(),
                    );
                    if response.drag_started() {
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
        // Settings need a readable backdrop; the floating pet/bar modes no longer use this card.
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

    fn paint_pet_backdrop(&self, painter: &egui::Painter, card: Rect) {
        let opacity = self.settings.opacity;
        for layer in 0..4 {
            let grow = 5.0 + layer as f32 * 3.0;
            painter.rect_filled(
                card.expand(grow).translate(Vec2::new(0.0, 2.0)),
                29.0 + grow,
                Color32::from_rgba_unmultiplied(43, 65, 96, 22 - layer * 4),
            );
        }

        let base_alpha = (244.0 * opacity).clamp(132.0, 244.0) as u8;
        painter.rect_filled(
            card,
            28.0,
            Color32::from_rgba_unmultiplied(230, 241, 252, base_alpha),
        );

        let window = Rect::from_min_size(
            Pos2::new(card.left() + 36.0, card.top() + 56.0),
            Vec2::new(146.0, 132.0),
        );
        painter.rect_filled(
            window,
            42.0,
            Color32::from_rgba_unmultiplied(
                153,
                208,
                240,
                (195.0 * opacity).clamp(68.0, 195.0) as u8,
            ),
        );
        painter.rect_stroke(
            window,
            42.0,
            Stroke::new(
                2.4_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, (165.0 * opacity) as u8),
            ),
            StrokeKind::Inside,
        );
        ellipse(
            painter,
            Pos2::new(window.left() + 43.0, window.top() + 43.0),
            Vec2::new(20.0, 8.0),
            Color32::from_rgba_unmultiplied(255, 255, 255, (155.0 * opacity) as u8),
        );
        ellipse(
            painter,
            Pos2::new(window.left() + 55.0, window.top() + 38.0),
            Vec2::new(14.0, 9.0),
            Color32::from_rgba_unmultiplied(255, 255, 255, (155.0 * opacity) as u8),
        );
        painter.circle_filled(
            Pos2::new(window.right() - 31.0, window.top() + 35.0),
            13.0,
            Color32::from_rgba_unmultiplied(255, 226, 157, (175.0 * opacity) as u8),
        );

        let desk = Rect::from_min_max(
            Pos2::new(card.left() + 12.0, card.bottom() - 116.0),
            Pos2::new(card.right() - 12.0, card.bottom() - 12.0),
        );
        painter.rect_filled(
            desk,
            24.0,
            Color32::from_rgba_unmultiplied(
                194,
                216,
                240,
                (175.0 * opacity).clamp(62.0, 178.0) as u8,
            ),
        );
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(card.left() + 22.0, card.top() + 12.0),
                Pos2::new(card.right() - 22.0, card.top() + 13.0),
            ),
            0.5,
            Color32::from_rgba_unmultiplied(255, 255, 255, 135),
        );
        painter.rect_stroke(
            card,
            28.0,
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, (155.0 * opacity) as u8),
            ),
            StrokeKind::Inside,
        );
    }

    fn paint_pet_controls(&self, painter: &egui::Painter, card: Rect) {
        if self.mouse_passthrough_applied {
            return;
        }
        let (settings_rect, hide_rect) = pet_action_rects(card);
        for rect in [settings_rect, hide_rect] {
            painter.rect_filled(
                rect.translate(Vec2::new(0.0, 1.5)),
                10.0,
                Color32::from_rgba_unmultiplied(86, 109, 144, 38),
            );
            painter.rect_filled(
                rect,
                10.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, 232),
            );
            painter.rect_stroke(
                rect,
                10.0,
                Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(183, 199, 221, 185)),
                StrokeKind::Inside,
            );
        }

        let icon = Color32::from_rgb(72, 91, 121);
        for row in 0..3 {
            let y = settings_rect.center().y - 5.0 + row as f32 * 5.0;
            painter.line_segment(
                [
                    Pos2::new(settings_rect.center().x - 7.0, y),
                    Pos2::new(settings_rect.center().x + 7.0, y),
                ],
                Stroke::new(1.5_f32, icon),
            );
            let knob_x = settings_rect.center().x
                + match row {
                    0 => -3.5,
                    1 => 3.5,
                    _ => -1.0,
                };
            painter.circle_filled(Pos2::new(knob_x, y), 2.0, Color32::WHITE);
            painter.circle_filled(Pos2::new(knob_x, y), 1.2, icon);
        }
        painter.line_segment(
            [
                Pos2::new(hide_rect.center().x - 6.0, hide_rect.center().y),
                Pos2::new(hide_rect.center().x + 6.0, hide_rect.center().y),
            ],
            Stroke::new(1.8_f32, icon),
        );
    }

    fn paint_pet_mode(&self, painter: &egui::Painter, area: Rect) {
        let card = area.shrink(6.0);
        self.paint_pet_backdrop(painter, card);

        let keyboard = self.settings.show_mini_keyboard.then(|| {
            let width = (card.width() - 164.0).clamp(286.0, 364.0);
            Rect::from_min_size(
                Pos2::new(card.center().x - width * 0.5, card.bottom() - 102.0),
                Vec2::new(width, 84.0),
            )
        });
        let keyboard_top = keyboard.map(|rect| rect.top());
        self.paint_pet_scene(painter, card, keyboard_top);

        let history_rect = if let Some(keyboard) = keyboard {
            Rect::from_min_size(
                Pos2::new(card.right() - 236.0, keyboard.top() - 40.0),
                Vec2::new(212.0, 28.0),
            )
        } else {
            Rect::from_min_size(
                Pos2::new(card.right() - 236.0, card.bottom() - 74.0),
                Vec2::new(212.0, 28.0),
            )
        };
        self.paint_recent(painter, history_rect);
        if let Some(keyboard) = keyboard {
            self.paint_mini_keyboard(painter, keyboard);
        }
        self.paint_pet_controls(painter, card);
    }

    fn paint_pet_scene(&self, painter: &egui::Painter, card: Rect, keyboard_top: Option<f32>) {
        let time = self.started.elapsed().as_secs_f32();
        let animate = self.settings.animate;
        let scale = (0.72 * self.settings.pet_scale).clamp(0.50, 0.94);
        let base_y = keyboard_top.map_or(card.bottom() - 28.0, |top| top + 12.0);
        let base = Pos2::new(
            card.left() + 112.0,
            base_y + if animate { self.bounce_y * scale } else { 0.0 },
        );
        self.paint_cat(painter, base, scale, time, animate);

        let speech_bottom = keyboard_top.map_or(card.bottom() - 94.0, |top| top - 70.0);
        let speech_zone = Rect::from_min_max(
            Pos2::new(card.left() + 158.0, card.top() + 48.0),
            Pos2::new(card.right() - 22.0, speech_bottom),
        );
        self.paint_speech(painter, speech_zone);
    }

    fn paint_speech(&self, painter: &egui::Painter, rect: Rect) {
        let alpha = self
            .last_key_at
            .map(|at| {
                let age = at.elapsed().as_secs_f32();
                if age < 1.45 {
                    1.0
                } else {
                    ((2.35 - age) / 0.9).clamp(0.0, 1.0)
                }
            })
            .unwrap_or(1.0);
        if alpha <= 0.0 {
            return;
        }
        let (label, hint) = match self.last_key {
            Some(key) => (format!("{}!", friendly_name(key)), "按得不错"),
            None => ("你好呀！".to_owned(), "随便按个键"),
        };
        let max_width = (rect.width() - 18.0).max(110.0);
        let bubble_width =
            (label.chars().count() as f32 * 9.5 + 36.0).clamp(118.0, max_width.min(194.0));
        let bubble = Rect::from_min_size(
            Pos2::new(rect.left() + 7.0, rect.top() + 8.0),
            Vec2::new(bubble_width, 62.0),
        );
        let fill = with_alpha(Color32::from_rgb(255, 246, 226), alpha * 0.96);
        painter.add(Shape::convex_polygon(
            vec![
                Pos2::new(bubble.left() + 20.0, bubble.bottom() - 1.0),
                Pos2::new(bubble.left() - 8.0, bubble.bottom() + 7.0),
                Pos2::new(bubble.left() + 36.0, bubble.bottom() - 1.0),
            ],
            fill,
            Stroke::NONE,
        ));
        painter.rect_filled(bubble, 15.0, fill);
        let label_size = if label.chars().count() <= 4 {
            20.0
        } else {
            13.0
        };
        text(
            painter,
            Pos2::new(bubble.center().x, bubble.top() + 23.0),
            &label,
            label_size,
            with_alpha(INK, alpha),
            Align2::CENTER_CENTER,
        );
        text(
            painter,
            Pos2::new(bubble.center().x, bubble.top() + 43.0),
            hint,
            8.4,
            with_alpha(Color32::from_rgb(120, 82, 78), alpha),
            Align2::CENTER_CENTER,
        );
    }

    fn paint_recent(&self, painter: &egui::Painter, rect: Rect) {
        let items = self.displayed_history();
        painter.rect_filled(
            rect.translate(Vec2::new(0.0, 2.0)),
            13.0,
            Color32::from_rgba_unmultiplied(70, 94, 127, 28),
        );
        painter.rect_filled(
            rect,
            13.0,
            Color32::from_rgba_unmultiplied(
                255,
                255,
                255,
                (218.0 * self.settings.opacity).clamp(112.0, 224.0) as u8,
            ),
        );
        painter.rect_stroke(
            rect,
            13.0,
            Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(180, 197, 220, 158)),
            StrokeKind::Inside,
        );
        const LABEL_SIZE: f32 = 8.3;
        const KEY_SIZE: f32 = 7.5;
        const GAP: f32 = 5.0;
        let label = "最近";
        let label_width = approx_text_width(label, LABEL_SIZE);
        text(
            painter,
            Pos2::new(rect.left() + 12.0, rect.center().y),
            label,
            LABEL_SIZE,
            Color32::from_rgb(116, 133, 161),
            Align2::LEFT_CENTER,
        );
        painter.circle_filled(
            Pos2::new(rect.left() + 12.0 + label_width + 7.0, rect.center().y),
            1.7,
            TEAL,
        );
        let keys_left = rect.left() + 12.0 + label_width + 15.0;
        let keys_right = rect.right() - 12.0;
        if items.is_empty() {
            text(
                painter,
                Pos2::new(keys_left, rect.center().y),
                "等待输入",
                KEY_SIZE,
                Color32::from_rgb(139, 153, 177),
                Align2::LEFT_CENTER,
            );
            return;
        }

        let available = (keys_right - keys_left).max(0.0);
        let mut start = items.len();
        let mut total_width = 0.0_f32;
        for (count, index) in (0..items.len()).rev().enumerate() {
            let key_width = approx_text_width(&compact_key_label(items[index]), KEY_SIZE);
            let advance = key_width + if count == 0 { 0.0 } else { GAP };
            if count >= self.settings.recent_count || total_width + advance > available {
                break;
            }
            total_width += advance;
            start = index;
        }
        if start == items.len() {
            start = items.len() - 1;
            total_width = approx_text_width(&compact_key_label(items[start]), KEY_SIZE);
        }

        let mut x = keys_right - total_width;
        for index in start..items.len() {
            let label = compact_key_label(items[index]);
            let newest = index + 1 == items.len();
            text(
                painter,
                Pos2::new(x, rect.center().y),
                &label,
                KEY_SIZE,
                if newest {
                    Color32::from_rgb(36, 155, 148)
                } else {
                    Color32::from_rgb(105, 122, 151)
                },
                Align2::LEFT_CENTER,
            );
            x += approx_text_width(&label, KEY_SIZE) + GAP;
        }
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

        let base_key_size = 20.0_f32;
        let base_plus_size = 15.0_f32;
        let base_inner_gap = 6.5_f32;
        let base_token_gap = 15.0_f32;
        let pad_x = 23.0_f32;
        let available_width = (area.width() - pad_x * 2.0 - 12.0).max(64.0);
        let mut first = 0;
        while first + 1 < tokens.len()
            && bar_tokens_width(
                &tokens[first..],
                base_key_size,
                base_plus_size,
                base_inner_gap,
                base_token_gap,
            ) > available_width
        {
            first += 1;
        }
        let visible = &tokens[first..];
        let base_width = bar_tokens_width(
            visible,
            base_key_size,
            base_plus_size,
            base_inner_gap,
            base_token_gap,
        );
        let scale = (available_width / base_width.max(1.0)).min(1.0);
        let key_size = base_key_size * scale;
        let plus_size = base_plus_size * scale;
        let inner_gap = base_inner_gap * scale;
        let token_gap = base_token_gap * scale;
        let plus_width = approx_text_width("+", plus_size);
        let content_width = bar_tokens_width(visible, key_size, plus_size, inner_gap, token_gap);
        let pill_width = (content_width + pad_x * 2.0)
            .max(72.0)
            .min((area.width() - 12.0).max(72.0));
        let pill = Rect::from_center_size(area.center(), Vec2::new(pill_width, 52.0));

        for layer in 0..3 {
            let expand = 1.0 + layer as f32 * 2.0;
            painter.rect_filled(
                pill.expand(expand),
                17.0 + expand,
                Color32::from_rgba_unmultiplied(0, 0, 0, ((30 - layer * 7) as f32 * fade) as u8),
            );
        }
        let pill_alpha = (242.0 * self.settings.opacity * fade).clamp(0.0, 255.0) as u8;
        painter.rect_filled(
            pill,
            17.0,
            Color32::from_rgba_unmultiplied(20, 23, 38, pill_alpha),
        );
        painter.rect_stroke(
            pill,
            17.0,
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(
                    111,
                    231,
                    221,
                    (82.0 * self.settings.opacity * fade) as u8,
                ),
            ),
            StrokeKind::Inside,
        );

        let mut x = pill.center().x - content_width * 0.5;
        for (token_index, token) in visible.iter().enumerate() {
            let is_latest_token = token_index + 1 == visible.len();
            let labels: Vec<&str> = token.iter().map(|key| bar_key_label(*key)).collect();
            let label_widths: Vec<f32> = labels
                .iter()
                .map(|label| approx_text_width(label, key_size))
                .collect();
            for (index, (key, label)) in token.iter().zip(labels.iter()).enumerate() {
                let color = if is_modifier(*key) {
                    if is_latest_token {
                        Color32::from_rgb(187, 199, 224)
                    } else {
                        Color32::from_rgb(143, 154, 181)
                    }
                } else if is_latest_token {
                    TEXT
                } else {
                    Color32::from_rgb(202, 211, 229)
                };
                text(
                    painter,
                    Pos2::new(x, pill.center().y),
                    label,
                    key_size,
                    with_alpha(color, fade),
                    Align2::LEFT_CENTER,
                );
                x += label_widths[index];
                if index + 1 < token.len() {
                    x += inner_gap;
                    text(
                        painter,
                        Pos2::new(x + plus_width * 0.5, pill.center().y),
                        "+",
                        plus_size,
                        with_alpha(TEAL, fade * if is_latest_token { 0.95 } else { 0.62 }),
                        Align2::CENTER_CENTER,
                    );
                    x += plus_width + inner_gap;
                }
            }
            if token_index + 1 < visible.len() {
                x += token_gap;
            }
        }
    }

    fn paint_cat(&self, painter: &egui::Painter, base: Pos2, s: f32, time: f32, animate: bool) {
        let breathe = if animate { (time * 2.2).sin() * s } else { 0.0 };
        let head_center = Pos2::new(base.x, base.y - 84.0 * s + breathe * 0.7);
        let ear_wiggle = if animate { (time * 2.5).sin() * s } else { 0.0 };

        ellipse(
            painter,
            Pos2::new(base.x, base.y + 3.0 * s),
            Vec2::new(52.0 * s, 7.5 * s),
            Color32::from_rgba_unmultiplied(0, 0, 0, 48),
        );

        for i in 0..=8 {
            let t = i as f32 / 8.0;
            let tail_x = base.x + 26.0 * s + 42.0 * s * t + 11.0 * s * (t * 3.2).sin();
            let tail_y = base.y - 30.0 * s - 42.0 * s * (t * 1.9).sin();
            painter.circle_filled(
                Pos2::new(tail_x, tail_y),
                (8.0 - 3.6 * t) * s,
                if i % 3 == 0 { FUR_LIGHT } else { FUR },
            );
        }

        let body_center = Pos2::new(base.x, base.y - 35.0 * s + breathe);
        painter.rect_filled(
            Rect::from_center_size(body_center, Vec2::new(77.0 * s, 64.0 * s)),
            29.0 * s,
            FUR,
        );
        ellipse(
            painter,
            Pos2::new(body_center.x, body_center.y + 12.0 * s),
            Vec2::new(23.0 * s, 19.0 * s),
            CREAM,
        );
        ellipse(
            painter,
            Pos2::new(base.x - 23.0 * s, base.y - 8.0 * s),
            Vec2::new(17.0 * s, 8.0 * s),
            FUR_LIGHT,
        );
        ellipse(
            painter,
            Pos2::new(base.x + 23.0 * s, base.y - 8.0 * s),
            Vec2::new(17.0 * s, 8.0 * s),
            FUR_LIGHT,
        );

        painter.add(Shape::convex_polygon(
            vec![
                Pos2::new(head_center.x - 34.0 * s, head_center.y - 15.0 * s),
                Pos2::new(
                    head_center.x - 28.0 * s + ear_wiggle,
                    head_center.y - 51.0 * s,
                ),
                Pos2::new(head_center.x - 5.0 * s, head_center.y - 30.0 * s),
            ],
            FUR,
            Stroke::NONE,
        ));
        painter.add(Shape::convex_polygon(
            vec![
                Pos2::new(head_center.x + 34.0 * s, head_center.y - 15.0 * s),
                Pos2::new(
                    head_center.x + 28.0 * s - ear_wiggle,
                    head_center.y - 51.0 * s,
                ),
                Pos2::new(head_center.x + 5.0 * s, head_center.y - 30.0 * s),
            ],
            FUR,
            Stroke::NONE,
        ));
        painter.add(Shape::convex_polygon(
            vec![
                Pos2::new(head_center.x - 27.0 * s, head_center.y - 21.0 * s),
                Pos2::new(
                    head_center.x - 24.0 * s + ear_wiggle,
                    head_center.y - 42.0 * s,
                ),
                Pos2::new(head_center.x - 13.0 * s, head_center.y - 29.0 * s),
            ],
            PINK,
            Stroke::NONE,
        ));
        painter.add(Shape::convex_polygon(
            vec![
                Pos2::new(head_center.x + 27.0 * s, head_center.y - 21.0 * s),
                Pos2::new(
                    head_center.x + 24.0 * s - ear_wiggle,
                    head_center.y - 42.0 * s,
                ),
                Pos2::new(head_center.x + 13.0 * s, head_center.y - 29.0 * s),
            ],
            PINK,
            Stroke::NONE,
        ));

        painter.circle_filled(head_center, 38.0 * s, FUR);
        ellipse(
            painter,
            Pos2::new(head_center.x, head_center.y + 17.0 * s),
            Vec2::new(20.0 * s, 13.0 * s),
            FUR_LIGHT,
        );

        let blink_cycle = time % 4.8;
        let blink = if animate && blink_cycle > 4.31 {
            (1.0 - ((blink_cycle - 4.46).abs() / 0.15)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let eye_h = 9.0 * (1.0 - blink * 0.88) * s;
        for sx in [-14.0, 14.0] {
            ellipse(
                painter,
                Pos2::new(head_center.x + sx * s, head_center.y - 4.0 * s),
                Vec2::new(4.2 * s, (eye_h * 0.5).max(0.8)),
                INK,
            );
            if blink < 0.45 {
                painter.circle_filled(
                    Pos2::new(head_center.x + (sx - 1.3) * s, head_center.y - 7.0 * s),
                    1.2 * s,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 225),
                );
            }
        }
        painter.circle_filled(
            Pos2::new(head_center.x - 22.0 * s, head_center.y + 9.0 * s),
            4.8 * s,
            Color32::from_rgba_unmultiplied(255, 143, 163, 105),
        );
        painter.circle_filled(
            Pos2::new(head_center.x + 22.0 * s, head_center.y + 9.0 * s),
            4.8 * s,
            Color32::from_rgba_unmultiplied(255, 143, 163, 105),
        );
        painter.circle_filled(
            Pos2::new(head_center.x, head_center.y + 8.0 * s),
            2.2 * s,
            PINK,
        );
        for side in [-1.0, 1.0] {
            painter.line_segment(
                [
                    Pos2::new(head_center.x + side * 3.0 * s, head_center.y + 12.0 * s),
                    Pos2::new(head_center.x + side * 7.0 * s, head_center.y + 15.0 * s),
                ],
                Stroke::new(1.0_f32, INK),
            );
            for dy in [-2.0, 5.0] {
                painter.line_segment(
                    [
                        Pos2::new(
                            head_center.x + side * 23.0 * s,
                            head_center.y + (6.0 + dy) * s,
                        ),
                        Pos2::new(
                            head_center.x + side * 35.0 * s,
                            head_center.y + (4.0 + dy * 1.3) * s,
                        ),
                    ],
                    Stroke::new(0.75_f32, Color32::from_rgba_unmultiplied(74, 45, 54, 125)),
                );
            }
        }

        let neck = Pos2::new(head_center.x, head_center.y + 34.0 * s);
        painter.add(Shape::convex_polygon(
            vec![
                neck,
                Pos2::new(neck.x - 13.0 * s, neck.y - 6.0 * s),
                Pos2::new(neck.x - 13.0 * s, neck.y + 6.0 * s),
            ],
            TEAL,
            Stroke::NONE,
        ));
        painter.add(Shape::convex_polygon(
            vec![
                neck,
                Pos2::new(neck.x + 13.0 * s, neck.y - 6.0 * s),
                Pos2::new(neck.x + 13.0 * s, neck.y + 6.0 * s),
            ],
            TEAL,
            Stroke::NONE,
        ));
        painter.circle_filled(neck, 3.3 * s, Color32::from_rgb(80, 196, 186));

        for particle in &self.particles {
            let life = (particle.life / particle.max_life).clamp(0.0, 1.0);
            let pos = Pos2::new(
                head_center.x + particle.x * s,
                head_center.y + particle.y * s,
            );
            let color = with_alpha(particle.color, life);
            let size = particle.size * s * (0.55 + life * 0.7);
            if particle.seed % 2 == 0 {
                painter.circle_filled(pos, size, color);
            } else {
                painter.line_segment(
                    [
                        Pos2::new(pos.x - size, pos.y),
                        Pos2::new(pos.x + size, pos.y),
                    ],
                    Stroke::new(1.1_f32, color),
                );
                painter.line_segment(
                    [
                        Pos2::new(pos.x, pos.y - size),
                        Pos2::new(pos.x, pos.y + size),
                    ],
                    Stroke::new(1.1_f32, color),
                );
            }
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
                                RichText::new("小巧、半透明、完全本地的键盘桌宠")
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
                        RichText::new("点击完成后应用模式与窗口尺寸。")
                            .size(9.5)
                            .color(MUTED),
                    );
                    ui.add_space(4.0);
                    ui.separator();

                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            Vec2::new(212.0, 158.0),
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
                                ui.add_enabled_ui(draft.mode == DisplayMode::Pet, |ui| {
                                    ui.add(
                                        egui::Slider::new(&mut draft.pet_scale, 0.7..=1.3)
                                            .custom_formatter(|value, _| {
                                                format!("{:.0}%", value * 100.0)
                                            })
                                            .text("桌宠大小"),
                                    );
                                    ui.checkbox(&mut draft.show_mini_keyboard, RichText::new("迷你键盘（默认显示）").size(12.0).color(TEXT));
                                });
                                ui.add_enabled_ui(draft.mode == DisplayMode::Pet, |ui| {
                                    ui.add(
                                        egui::Slider::new(&mut draft.recent_count, 4..=24)
                                            .text("桌宠历史按键"),
                                    );
                                });
                            },
                        );
                        ui.add_space(12.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(222.0, 158.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.label(RichText::new("行为").size(9.0).color(MUTED));
                                ui.checkbox(&mut draft.animate, RichText::new("桌宠动画").size(12.5).color(TEXT));
                                ui.checkbox(&mut draft.show_modifiers, RichText::new("显示 Ctrl / Shift 等修饰键").size(12.0).color(TEXT));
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
                                ui.checkbox(&mut draft.click_through, RichText::new("鼠标穿透（不挡桌面）").size(12.0).color(TEXT));
                                ui.label(
                                    RichText::new(
                                        "随时可按 Ctrl+Alt+L 切换鼠标穿透。",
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
                            "Ctrl+Alt+S 设置   Ctrl+Alt+B 桌宠/弹幕   Ctrl+Alt+L 鼠标   Ctrl+Alt+H 隐藏   Ctrl+Alt+Q 退出",
                        )
                        .size(9.5)
                        .color(TEXT),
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

        let busy = self.settings.animate
            && (self
                .last_key_at
                .is_some_and(|at| at.elapsed() < Duration::from_millis(900))
                || !self.particles.is_empty()
                || self.bounce_velocity.abs() > 0.5);
        let bar_busy = self.settings.mode == DisplayMode::Bar && self.bar_alpha() > 0.0;
        if self.settings_open {
            ctx.request_repaint_after(Duration::from_millis(120));
        } else if bar_busy || busy {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.settings.animate {
            // Low-cost idle animation. Key events request an immediate frame.
            ctx.request_repaint_after(Duration::from_millis(100));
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

fn compact_key_label(key: Keycode) -> String {
    let name = friendly_name(key);
    if name.chars().count() <= 2 {
        return name.to_owned();
    }
    match key {
        Keycode::Space => "SP".to_owned(),
        Keycode::Enter => "ENT".to_owned(),
        Keycode::Backspace => "BS".to_owned(),
        Keycode::Escape => "ESC".to_owned(),
        Keycode::Tab => "TAB".to_owned(),
        Keycode::CapsLock => "CAP".to_owned(),
        Keycode::Delete => "DEL".to_owned(),
        Keycode::Insert => "INS".to_owned(),
        Keycode::PageUp => "PGU".to_owned(),
        Keycode::PageDown => "PGD".to_owned(),
        Keycode::Up => "UP".to_owned(),
        Keycode::Down => "DN".to_owned(),
        Keycode::Left => "LF".to_owned(),
        Keycode::Right => "RT".to_owned(),
        Keycode::LShift | Keycode::RShift => "SHF".to_owned(),
        Keycode::LControl | Keycode::RControl => "CTL".to_owned(),
        Keycode::LAlt | Keycode::RAlt => "ALT".to_owned(),
        Keycode::LMeta | Keycode::RMeta => "WIN".to_owned(),
        _ => {
            let short: String = name.chars().take(4).collect();
            short
        }
    }
}

fn text(
    painter: &egui::Painter,
    pos: Pos2,
    value: impl ToString,
    size: f32,
    color: Color32,
    anchor: Align2,
) {
    painter.text(
        pos,
        anchor,
        value,
        FontId::new(size, FontFamily::Proportional),
        color,
    );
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

fn bar_token_width(token: &[Keycode], key_size: f32, plus_size: f32, inner_gap: f32) -> f32 {
    let labels_width: f32 = token
        .iter()
        .map(|key| approx_text_width(bar_key_label(*key), key_size))
        .sum();
    labels_width
        + token.len().saturating_sub(1) as f32
            * (approx_text_width("+", plus_size) + inner_gap * 2.0)
}

fn bar_tokens_width(
    tokens: &[&[Keycode]],
    key_size: f32,
    plus_size: f32,
    inner_gap: f32,
    token_gap: f32,
) -> f32 {
    let width: f32 = tokens
        .iter()
        .map(|token| bar_token_width(token, key_size, plus_size, inner_gap))
        .sum();
    width + tokens.len().saturating_sub(1) as f32 * token_gap
}

fn approx_text_width(value: &str, size: f32) -> f32 {
    value
        .chars()
        .map(|ch| {
            if ch == ' ' {
                size * 0.34
            } else if ch.is_ascii() {
                size * 0.58
            } else {
                size
            }
        })
        .sum()
}

fn ellipse(painter: &egui::Painter, center: Pos2, radii: Vec2, color: Color32) {
    let points: Vec<Pos2> = (0..36)
        .map(|i| {
            let angle = i as f32 / 36.0 * std::f32::consts::TAU;
            Pos2::new(
                center.x + angle.cos() * radii.x,
                center.y + angle.sin() * radii.y,
            )
        })
        .collect();
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

fn pet_action_rects(card: Rect) -> (Rect, Rect) {
    let mid = card.bottom() - 34.0;
    (
        Rect::from_center_size(Pos2::new(card.right() - 59.0, mid), Vec2::new(27.0, 27.0)),
        Rect::from_center_size(Pos2::new(card.right() - 28.0, mid), Vec2::new(27.0, 27.0)),
    )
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
