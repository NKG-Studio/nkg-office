use egui::{scroll_area::ScrollAreaOutput, *};
use std::{ops::RangeInclusive, path::PathBuf};

#[cfg(feature = "frost")]
mod frost;
#[cfg(feature = "frost")]
pub use frost::enable_frost;

const TINT: Color32 = Color32::from_rgba_unmultiplied_const(31, 35, 46, 36);
const LIQUID: Color32 = Color32::from_rgba_unmultiplied_const(31, 35, 46, 24);
const SCROLL_HIGHLIGHT: f32 = 0.75;

pub const BG: Color32 = Color32::from_rgb(23, 24, 29);
/// Darker frosted surface for floating windows and menus.
pub const POPUP: Color32 = Color32::from_rgba_unmultiplied_const(35, 39, 51, 212);
pub const INK: Color32 = Color32::from_rgb(235, 237, 244);
pub const MUTED: Color32 = Color32::from_rgb(166, 173, 189);
pub const ACCENT: Color32 = Color32::from_rgb(255, 151, 95);
const PRIMARY_FILL: Color32 = Color32::from_rgb(217, 128, 80);
pub const ACCENT_INK: Color32 = Color32::from_rgb(32, 23, 18);
pub const LINE: Color32 = Color32::from_rgba_premultiplied(36, 36, 36, 36);
pub const RADIUS: u8 = 5;
pub const CONTROL: f32 = 28.;
pub const GAP: f32 = 6.;
pub const SIDEBAR: f32 = 200.;
pub const TOP_BAR: f32 = 48.;

pub fn configure(ctx: &Context) {
    let windows = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:/Windows".into()));
    for path in [
        windows.join("Fonts/msyh.ttc"),
        windows.join("Fonts/simhei.ttf"),
        PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
        PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
        PathBuf::from("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc"),
    ] {
        if let Ok(data) = std::fs::read(path) {
            let mut fonts = FontDefinitions::default();
            fonts
                .font_data
                .insert("cjk".into(), FontData::from_owned(data).into());
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push("cjk".into());
            }
            ctx.set_fonts(fonts);
            break;
        }
    }
    ctx.set_theme(ThemePreference::Dark);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = Vec2::splat(GAP);
        s.spacing.button_padding = vec2(10., 5.);
        s.spacing.interact_size.y = CONTROL;
        s.spacing.scroll = style::ScrollStyle {
            floating_width: 4.,
            bar_width: 7.,
            bar_outer_margin: 2.,
            handle_min_length: 20.,
            active_handle_opacity: 0.,
            interact_handle_opacity: SCROLL_HIGHLIGHT,
            active_background_opacity: 0.,
            interact_background_opacity: 0.,
            ..style::ScrollStyle::floating()
        };
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.window_fill = POPUP;
        v.window_corner_radius = RADIUS.into();
        v.menu_corner_radius = RADIUS.into();
        v.extreme_bg_color = Color32::from_rgba_unmultiplied(12, 14, 20, 107);
        v.selection.bg_fill = Color32::from_rgba_unmultiplied(255, 151, 95, 38);
        v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
        v.widgets.hovered.weak_bg_fill = Color32::from_white_alpha(20);
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.fg_stroke.color = INK;
            w.corner_radius = RADIUS.into();
            w.expansion = 0.;
        }
    });
}

#[derive(Clone, Default)]
struct Drift {
    elapsed: f64,
    previous: Option<f64>,
}

impl Drift {
    fn advance(&mut self, now: f64, focused: bool) {
        if let Some(previous) = self.previous {
            self.elapsed += (now - previous).clamp(0., 0.25);
        }
        self.previous = focused.then_some(now);
    }

    fn offset(&self, seconds: f64) -> f32 {
        (self.elapsed * std::f64::consts::PI / seconds).sin() as f32 * 0.18
    }
}

pub fn backdrop(ui: &Ui) {
    let key = Id::unique("nkg-ui-resa-backdrop");
    let texture = ui
        .data(|data| data.get_temp::<TextureHandle>(key))
        .unwrap_or_else(|| {
            let rgb = Color32::from_rgb;
            // Transparent rows fade the outer strips into the middle one. The
            // GPU only moves the UVs; the texture is never regenerated per frame.
            let mut image = ColorImage::filled([5, 5], Color32::TRANSPARENT);
            image.pixels_mut()[..5].copy_from_slice(&[
                rgb(65, 38, 66),
                rgb(19, 51, 56),
                rgb(26, 40, 65),
                rgb(40, 29, 55),
                rgb(16, 68, 73),
            ]);
            image.pixels_mut()[10..15].copy_from_slice(&[
                rgb(46, 27, 61),
                rgb(16, 42, 50),
                rgb(17, 21, 43),
                rgb(35, 24, 46),
                rgb(14, 60, 67),
            ]);
            image.pixels_mut()[20..].copy_from_slice(&[
                rgb(16, 57, 67),
                rgb(34, 24, 42),
                rgb(22, 24, 34),
                rgb(18, 26, 42),
                rgb(57, 32, 61),
            ]);
            let texture = ui.ctx().load_texture("resa", image, TextureOptions::LINEAR);
            ui.data_mut(|data| data.insert_temp(key, texture.clone()));
            texture
        });
    let (now, focused) = ui.input(|i| (i.time, i.focused && i.viewport().minimized != Some(true)));
    let drift = if ui.style().animation_time > 0. {
        if focused {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        let id = key.with(ui.ctx().viewport_id());
        ui.data_mut(|data| {
            let clock = data.get_temp_mut_or_default::<Drift>(id);
            clock.advance(now, focused);
            clock.clone()
        })
    } else {
        Drift::default()
    };
    let rect = ui.max_rect();
    let strip = |area, offset, top, bottom| {
        let uv = Rect::from_min_max(pos2(0.3 + offset, top), pos2(0.7 + offset, bottom));
        ui.painter().image(texture.id(), area, uv, Color32::WHITE);
    };
    strip(rect, -drift.offset(18.), 0.5, 0.5);
    strip(
        Rect::from_min_max(rect.min, rect.right_center()),
        drift.offset(12.),
        0.1,
        0.3,
    );
    strip(
        Rect::from_min_max(rect.left_center(), rect.max),
        drift.offset(15.),
        0.7,
        0.9,
    );
}

/// Diffuse surface for text and dense lists.
pub fn glass() -> Frame {
    Frame::new()
        .inner_margin(9)
        .corner_radius(RADIUS)
        .fill(TINT)
        .stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(29)))
        .shadow(epaint::Shadow {
            offset: [0, 3],
            blur: 14,
            spread: 0,
            color: Color32::from_black_alpha(48),
        })
}

/// Refractive surface for short toolbars. Keep the contents outside the blur pass.
pub fn liquid() -> Frame {
    glass().corner_radius(6).fill(LIQUID)
}

pub fn search<'a>(query: &'a mut String, hint: &'a str) -> TextEdit<'a> {
    TextEdit::singleline(query)
        .hint_text(hint)
        .margin(Margin::symmetric(8, 4))
        .align(Align2::LEFT_CENTER)
        .min_size(vec2(0., CONTROL))
        .desired_width(f32::INFINITY)
}

pub fn primary(text: impl Into<RichText>) -> impl Widget {
    let text = text.into().color(ACCENT_INK).strong();
    move |ui: &mut Ui| {
        ui.scope(|ui| {
            let widgets = &mut ui.visuals_mut().widgets;
            widgets.inactive.weak_bg_fill = PRIMARY_FILL;
            widgets.hovered.weak_bg_fill = ACCENT;
            widgets.active.weak_bg_fill = Color32::from_rgb(195, 115, 72);
            ui.add(Button::new(text).corner_radius(RADIUS).stroke(Stroke::NONE))
        })
        .inner
    }
}

pub fn scroll(id: impl egui::AsIdSalt) -> ScrollArea {
    ScrollArea::vertical().id_salt(id).auto_shrink([false; 2])
}

/// Wrap a configured `ScrollArea::show`, `show_rows` or `show_viewport` call.
/// egui owns scrolling, hit testing and pointer capture; only the thumb paint changes.
pub fn fade_scrollbars<R>(
    ui: &mut Ui,
    show: impl FnOnce(&mut Ui) -> ScrollAreaOutput<R>,
) -> ScrollAreaOutput<R> {
    let style = ui.spacing().scroll;
    ui.spacing_mut().scroll.interact_handle_opacity = 0.;
    let output = show(ui);
    ui.spacing_mut().scroll.interact_handle_opacity = style.interact_handle_opacity;

    let now = ui.input(|i| i.time);
    let viewport = output.inner_rect.size();
    for axis in 0..2 {
        let overflow = output.content_size[axis] - viewport[axis];
        if overflow <= 0. {
            continue;
        }
        // egui registers each native track under the area ID + axis (usize).
        let Some(track) = ui.ctx().read_response(output.id.with(axis)) else {
            continue;
        };
        let offset = output.state.clamped_offset()[axis];
        let id = track.id.with("thumb_fade");
        let hold = ui.data_mut(|data| {
            let (previous, until) = data.get_temp_mut_or(id, (offset, 0.0_f64));
            if *previous != offset {
                *previous = offset;
                *until = now + 0.45;
            }
            *until - now
        });

        let mut edge = track.rect;
        edge.max[1 - axis] += style.bar_outer_margin;
        edge.min[1 - axis] = edge.max[1 - axis] - 12.;
        let dragging = track.dragged() || track.is_pointer_button_down_on();
        let reveal = dragging || ui.rect_contains_pointer(edge);
        if !reveal && hold > 0. {
            ui.ctx().request_repaint_after_secs(hold as f32);
        }
        let visible = reveal || hold > 0.;
        let fade = ui
            .ctx()
            .animate_bool_with_time(id, visible, if visible { 0.12 } else { 0.22 });
        if fade == 0. {
            continue;
        }

        let mut thumb = track.rect;
        let span = thumb.size()[axis];
        let length = (span * viewport[axis] / output.content_size[axis])
            .max(style.handle_min_length)
            .min(span);
        thumb.min[axis] += (span - length) * offset / overflow;
        thumb.max[axis] = thumb.min[axis] + length;
        let opacity = if dragging || ui.rect_contains_pointer(thumb) {
            SCROLL_HIGHLIGHT
        } else {
            0.38
        };
        ui.painter().rect_filled(
            thumb,
            RADIUS,
            ui.visuals().text_color().gamma_multiply(fade * opacity),
        );
    }
    output
}

/// Horizontal slider with a 10-point thumb and full-height hit target.
pub fn slider(ui: &mut Ui, value: &mut f32, range: RangeInclusive<f32>) -> Response {
    const RADIUS: f32 = 5.;
    let size = vec2(ui.spacing().slider_width, CONTROL);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let x = rect.shrink(RADIUS).x_range();
    let old = *value;
    if let Some(p) = response.interact_pointer_pos() {
        response.request_focus();
        *value = remap_clamp(p.x, x, range.clone());
    }
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });
        ui.input(|i| {
            let delta =
                i.num_presses(Key::ArrowRight) as f32 - i.num_presses(Key::ArrowLeft) as f32;
            *value += delta * (range.end() - range.start()) / 100.;
            if i.key_pressed(Key::Home) {
                *value = *range.start();
            }
            if i.key_pressed(Key::End) {
                *value = *range.end();
            }
        });
    }
    *value = value.clamp(*range.start(), *range.end());
    if *value != old {
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::slider(ui.is_enabled(), *value as f64, ""));
    let y = rect.center().y;
    let thumb = pos2(remap_clamp(*value, range, x), y);
    let p = ui.painter();
    p.hline(x, y, Stroke::new(3.0_f32, LINE));
    p.hline(x.min..=thumb.x, y, Stroke::new(3.0_f32, ACCENT));
    if response.has_focus() || response.hovered() {
        p.circle_filled(thumb, 9., ui.visuals().selection.bg_fill);
    }
    p.circle_filled(thumb, RADIUS, ACCENT);
    response
}

#[cfg(test)]
#[test]
fn inactive_time_does_not_shift_the_backdrop_on_resume() {
    let mut clock = Drift::default();
    clock.advance(1.0, true);
    clock.advance(1.125, true);
    clock.advance(1.25, false);
    clock.advance(90.0, false);
    clock.advance(120.0, true);
    assert_eq!(clock.elapsed, 0.25);
    clock.advance(120.125, true);
    assert_eq!(clock.elapsed, 0.375);
}
