//! GNOME Settings 48–style 3-Card Visual Style Picker (`Follow System` / `Light` / `Dark`)
//! rendered with custom Cairo miniature desktop previews.

use std::cell::{Cell, RefCell};
use std::f64::consts::FRAC_PI_2;
use std::rc::Rc;

use forgecue::Theme;
use gtk4::cairo;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::i18n::{self, tr};
use crate::state::{AppController, plain_toast};
use crate::style;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StyleVariant {
    System,
    Light,
    Dark,
}

impl StyleVariant {
    pub(super) fn from_theme(theme: Theme) -> Self {
        match theme {
            Theme::Light | Theme::LightColorblind | Theme::LightTritanopia => Self::Light,
            Theme::Dark | Theme::DarkColorblind | Theme::DarkTritanopia | Theme::DarkDimmed => {
                Self::Dark
            }
            _ => Self::System,
        }
    }

    fn to_theme(self) -> Theme {
        match self {
            Self::System => Theme::System,
            Self::Light => Theme::Light,
            Self::Dark => Theme::Dark,
        }
    }

    fn label(self) -> &'static str {
        i18n::theme_label(self.to_theme())
    }
}

type StyleEntryList = Rc<
    RefCell<
        Vec<(
            StyleVariant,
            glib::WeakRef<gtk4::ToggleButton>,
            glib::WeakRef<gtk4::Label>,
        )>,
    >,
>;

/// Build GNOME Settings 48–style 3-Card Visual Style Picker (`Follow System` / `Light` / `Dark`).
pub(super) fn build_style_selector_row(
    controller: &AppController,
    dialog: &adw::PreferencesDialog,
    active_variant: StyleVariant,
    read_only: bool,
) -> adw::PreferencesRow {
    let row = adw::PreferencesRow::builder()
        .title(tr("Color Scheme"))
        .use_markup(false)
        .activatable(false)
        .selectable(false)
        .focusable(false)
        .build();

    let wrap = adw::WrapBox::builder()
        .child_spacing(12)
        .line_spacing(12)
        .align(0.5)
        .halign(gtk4::Align::Fill)
        .build();
    wrap.add_css_class("fc-style-picker-box");

    let variants = [
        StyleVariant::System,
        StyleVariant::Light,
        StyleVariant::Dark,
    ];
    let last_variant = Rc::new(Cell::new(active_variant));
    let syncing = Rc::new(Cell::new(false));
    let entries: StyleEntryList = Rc::new(RefCell::new(Vec::new()));
    let mut first_btn: Option<gtk4::ToggleButton> = None;

    for variant in variants {
        let is_selected = variant == active_variant;
        let card_col = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        card_col.set_halign(gtk4::Align::Center);

        let area = gtk4::DrawingArea::new();
        area.set_content_width(116);
        area.set_content_height(68);
        area.set_draw_func(move |_area, cr, width, height| {
            draw_style_preview(cr, f64::from(width), f64::from(height), variant);
        });

        let btn = gtk4::ToggleButton::new();
        btn.add_css_class("fc-style-preview-btn");
        btn.set_overflow(gtk4::Overflow::Hidden);
        btn.set_halign(gtk4::Align::Center);
        btn.set_child(Some(&area));
        btn.set_tooltip_text(Some(variant.label()));
        btn.set_sensitive(!read_only);
        if let Some(ref leader) = first_btn {
            btn.set_group(Some(leader));
        } else {
            first_btn = Some(btn.clone());
        }
        btn.set_active(is_selected);

        let caption = gtk4::Label::new(Some(variant.label()));
        caption.set_halign(gtk4::Align::Center);
        caption.set_justify(gtk4::Justification::Center);
        caption.set_wrap(true);
        caption.set_max_width_chars(16);
        caption.add_css_class(if is_selected {
            "caption-heading"
        } else {
            "caption"
        });
        btn.update_relation(&[gtk4::accessible::Relation::LabelledBy(&[
            caption.upcast_ref()
        ])]);

        let caption_click = gtk4::GestureClick::new();
        let btn_weak = btn.downgrade();
        caption_click.connect_released(move |_, _, _, _| {
            if let Some(b) = btn_weak.upgrade()
                && b.is_sensitive()
                && !b.is_active()
            {
                b.set_active(true);
            }
        });
        caption.add_controller(caption_click);

        entries
            .borrow_mut()
            .push((variant, btn.downgrade(), caption.downgrade()));

        wire_style_card_toggle(
            &btn,
            variant,
            controller.clone(),
            dialog.downgrade(),
            Rc::clone(&last_variant),
            Rc::clone(&syncing),
            Rc::clone(&entries),
        );

        card_col.append(&btn);
        card_col.append(&caption);
        wrap.append(&card_col);
    }

    row.set_child(Some(&wrap));
    row
}

fn wire_style_card_toggle(
    btn: &gtk4::ToggleButton,
    variant: StyleVariant,
    ctrl: AppController,
    dlg_weak: glib::WeakRef<adw::PreferencesDialog>,
    last_var: Rc<Cell<StyleVariant>>,
    sync_flag: Rc<Cell<bool>>,
    entries_ref: StyleEntryList,
) {
    btn.connect_toggled(move |toggle| {
        if sync_flag.get() || !toggle.is_active() || variant == last_var.get() {
            return;
        }
        let next = variant.to_theme();
        let ctrl_cb = ctrl.clone();
        let dlg_cb = dlg_weak.clone();
        let last_cb = Rc::clone(&last_var);
        let sync_cb = Rc::clone(&sync_flag);
        let entries_cb = Rc::clone(&entries_ref);
        ctrl.modify_config(
            move |c| c.ui.theme = next,
            move |res| match res {
                Ok(_) => {
                    last_cb.set(variant);
                    update_style_captions(&entries_cb, variant, false);
                    style::apply_theme(next);
                    ctrl_cb.notify_listeners();
                }
                Err(err) => {
                    if let Some(dlg) = dlg_cb.upgrade() {
                        dlg.add_toast(plain_toast(i18n::error_description(err.kind())));
                    }
                    let prev = last_cb.get();
                    sync_cb.set(true);
                    update_style_captions(&entries_cb, prev, true);
                    sync_cb.set(false);
                }
            },
        );
    });
}

fn update_style_captions(entries_ref: &StyleEntryList, active: StyleVariant, restore_toggle: bool) {
    let list = entries_ref.borrow().clone();
    for (v, btn_weak, lbl_weak) in list {
        let is_active = v == active;
        if restore_toggle
            && is_active
            && let Some(btn) = btn_weak.upgrade()
            && !btn.is_active()
        {
            btn.set_active(true);
        }
        if let Some(lbl) = lbl_weak.upgrade() {
            if is_active {
                lbl.remove_css_class("caption");
                lbl.add_css_class("caption-heading");
            } else {
                lbl.remove_css_class("caption-heading");
                lbl.add_css_class("caption");
            }
        }
    }
}

fn draw_style_preview(cr: &cairo::Context, w: f64, h: f64, variant: StyleVariant) {
    const CANON_W: f64 = 144.0;
    const CANON_H: f64 = 84.0;
    let _ = cr.save();
    cr.scale(w / CANON_W, h / CANON_H);
    rounded_rect(cr, 0.0, 0.0, CANON_W, CANON_H, 9.0);
    cr.clip();

    match variant {
        StyleVariant::Light => draw_gnome_desktop_preview(cr, CANON_W, CANON_H, false),
        StyleVariant::Dark => draw_gnome_desktop_preview(cr, CANON_W, CANON_H, true),
        StyleVariant::System => {
            let mid = (CANON_W * 0.5).round();

            let _ = cr.save();
            cr.rectangle(0.0, 0.0, mid, CANON_H);
            cr.clip();
            draw_gnome_desktop_preview(cr, CANON_W, CANON_H, false);
            let _ = cr.restore();

            let _ = cr.save();
            cr.rectangle(mid, 0.0, CANON_W - mid, CANON_H);
            cr.clip();
            draw_gnome_desktop_preview(cr, CANON_W, CANON_H, true);
            let _ = cr.restore();

            cr.set_source_rgba(1.0, 1.0, 1.0, 0.24);
            cr.set_line_width(1.0);
            cr.move_to(mid + 0.5, 0.0);
            cr.line_to(mid + 0.5, CANON_H);
            let _ = cr.stroke();
        }
    }

    let _ = cr.restore();
}

struct PreviewPalette {
    p1: (f64, f64, f64),
    p2: (f64, f64, f64),
    p3: (f64, f64, f64),
    ink_hi: (f64, f64, f64, f64),
    ink_mid: (f64, f64, f64, f64),
    ink_lo: (f64, f64, f64, f64),
    accent: (f64, f64, f64, f64),
    card_bg: (f64, f64, f64, f64),
    sep_rgba: (f64, f64, f64, f64),
}

impl PreviewPalette {
    fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                p1: (0.180, 0.180, 0.196),
                p2: (0.157, 0.157, 0.173),
                p3: (0.133, 0.133, 0.149),
                ink_hi: (0.92, 0.92, 0.94, 0.85),
                ink_mid: (0.84, 0.84, 0.88, 0.42),
                ink_lo: (0.78, 0.78, 0.84, 0.22),
                accent: (0.471, 0.682, 0.929, 0.95),
                card_bg: (0.205, 0.205, 0.224, 1.0),
                sep_rgba: (1.0, 1.0, 1.0, 0.08),
            }
        } else {
            Self {
                p1: (0.922, 0.922, 0.929),
                p2: (0.953, 0.953, 0.961),
                p3: (0.980, 0.980, 0.984),
                ink_hi: (0.14, 0.14, 0.18, 0.72),
                ink_mid: (0.20, 0.20, 0.24, 0.34),
                ink_lo: (0.24, 0.24, 0.28, 0.18),
                accent: (0.208, 0.518, 0.894, 0.95),
                card_bg: (1.0, 1.0, 1.0, 1.0),
                sep_rgba: (0.0, 0.0, 0.0, 0.08),
            }
        }
    }
}

fn draw_gnome_desktop_preview(cr: &cairo::Context, w: f64, h: f64, dark: bool) {
    draw_preview_wallpaper(cr, w, h, dark);
    draw_preview_window(cr, w, h, dark, &PreviewPalette::for_mode(dark));
}

fn draw_preview_wallpaper(cr: &cairo::Context, w: f64, h: f64, dark: bool) {
    let bg_grad = cairo::LinearGradient::new(0.0, 0.0, w, h);
    if dark {
        bg_grad.add_color_stop_rgb(0.0, 0.145, 0.245, 0.395);
        bg_grad.add_color_stop_rgb(1.0, 0.075, 0.125, 0.220);
    } else {
        bg_grad.add_color_stop_rgb(0.0, 0.545, 0.765, 0.965);
        bg_grad.add_color_stop_rgb(1.0, 0.235, 0.530, 0.885);
    }
    let _ = cr.set_source(&bg_grad);
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();

    let _ = cr.save();
    cr.arc(w * 0.85, h * 0.12, w * 0.52, 0.0, std::f64::consts::TAU);
    if dark {
        cr.set_source_rgba(0.32, 0.56, 0.86, 0.16);
    } else {
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.18);
    }
    let _ = cr.fill();
    let _ = cr.restore();

    cr.set_source_rgba(0.07, 0.08, 0.10, if dark { 0.82 } else { 0.68 });
    cr.rectangle(0.0, 0.0, w, 9.0);
    let _ = cr.fill();

    cr.set_source_rgba(1.0, 1.0, 1.0, 0.78);
    rounded_rect(cr, (w - 18.0) * 0.5, 3.0, 18.0, 3.0, 1.5);
    let _ = cr.fill();
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.55);
    rounded_rect(cr, 6.0, 3.0, 8.0, 3.0, 1.5);
    let _ = cr.fill();
}

fn draw_preview_window(cr: &cairo::Context, w: f64, h: f64, dark: bool, pal: &PreviewPalette) {
    let wx = 12.0;
    let wy = 15.0;
    let ww = w - 24.0;
    let wh = h - 23.0;
    let radius = 5.5;

    cr.set_source_rgba(0.0, 0.0, 0.0, if dark { 0.42 } else { 0.22 });
    rounded_rect(cr, wx, wy + 2.0, ww, wh, radius);
    let _ = cr.fill();

    let _ = cr.save();
    rounded_rect(cr, wx, wy, ww, wh, radius);
    cr.clip();

    let pane1_w = (ww * 0.24).round();
    let pane2_w = (ww * 0.31).round();
    let pane3_x = wx + pane1_w + pane2_w;
    let pane3_w = ww - pane1_w - pane2_w;

    draw_preview_sidebar_pane(cr, wx, wy, pane1_w, wh, dark, pal);
    draw_preview_list_pane(cr, wx + pane1_w, wy, pane2_w, wh, dark, pal);
    draw_preview_detail_pane(cr, pane3_x, wy, pane3_w, wh, wx + ww, pal);

    cr.set_source_rgba(
        pal.sep_rgba.0,
        pal.sep_rgba.1,
        pal.sep_rgba.2,
        pal.sep_rgba.3,
    );
    cr.set_line_width(1.0);
    cr.move_to(wx + pane1_w + 0.5, wy);
    cr.line_to(wx + pane1_w + 0.5, wy + wh);
    cr.move_to(pane3_x + 0.5, wy);
    cr.line_to(pane3_x + 0.5, wy + wh);
    let _ = cr.stroke();
    let _ = cr.restore();

    let border_rgb = if dark { 1.0 } else { 0.0 };
    cr.set_source_rgba(
        border_rgb,
        border_rgb,
        border_rgb,
        if dark { 0.14 } else { 0.12 },
    );
    cr.set_line_width(0.8);
    rounded_rect(cr, wx + 0.4, wy + 0.4, ww - 0.8, wh - 0.8, radius);
    let _ = cr.stroke();
}

fn draw_preview_sidebar_pane(
    cr: &cairo::Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    dark: bool,
    pal: &PreviewPalette,
) {
    cr.set_source_rgb(pal.p1.0, pal.p1.1, pal.p1.2);
    cr.rectangle(x, y, w, h);
    let _ = cr.fill();

    cr.set_source_rgba(
        pal.ink_lo.0,
        pal.ink_lo.1,
        pal.ink_lo.2,
        if dark { 0.22 } else { 0.14 },
    );
    rounded_rect(cr, x + 3.0, y + 13.0, w - 6.0, 8.0, 2.5);
    let _ = cr.fill();

    for i in 0..4 {
        let ry = y + 13.5 + f64::from(i) * 9.5;
        let bar_w = if i == 0 { w - 11.0 } else { w - 13.0 };
        if i == 0 {
            cr.set_source_rgba(pal.ink_hi.0, pal.ink_hi.1, pal.ink_hi.2, pal.ink_hi.3 * 0.7);
        } else {
            cr.set_source_rgba(pal.ink_mid.0, pal.ink_mid.1, pal.ink_mid.2, pal.ink_mid.3);
        }
        rounded_rect(cr, x + 5.5, ry, bar_w.max(6.0), 2.8, 1.4);
        let _ = cr.fill();
    }
}

fn draw_preview_list_pane(
    cr: &cairo::Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    dark: bool,
    pal: &PreviewPalette,
) {
    cr.set_source_rgb(pal.p2.0, pal.p2.1, pal.p2.2);
    cr.rectangle(x, y, w, h);
    let _ = cr.fill();

    cr.set_source_rgba(
        pal.ink_lo.0,
        pal.ink_lo.1,
        pal.ink_lo.2,
        if dark { 0.24 } else { 0.14 },
    );
    rounded_rect(cr, x + 3.0, y + 11.0, w - 6.0, 13.5, 3.0);
    let _ = cr.fill();

    for i in 0..3 {
        let ry = y + 14.0 + f64::from(i) * 14.5;
        cr.set_source_rgba(pal.accent.0, pal.accent.1, pal.accent.2, pal.accent.3);
        cr.arc(x + 6.5, ry + 1.5, 1.5, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();

        cr.set_source_rgba(
            pal.ink_hi.0,
            pal.ink_hi.1,
            pal.ink_hi.2,
            pal.ink_hi.3 * 0.72,
        );
        rounded_rect(cr, x + 10.0, ry, w - 15.0, 2.6, 1.2);
        let _ = cr.fill();

        cr.set_source_rgba(pal.ink_mid.0, pal.ink_mid.1, pal.ink_mid.2, pal.ink_mid.3);
        rounded_rect(cr, x + 10.0, ry + 4.8, (w - 20.0).max(8.0), 2.0, 1.0);
        let _ = cr.fill();
    }
}

fn draw_preview_detail_pane(
    cr: &cairo::Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    win_right: f64,
    pal: &PreviewPalette,
) {
    cr.set_source_rgb(pal.p3.0, pal.p3.1, pal.p3.2);
    cr.rectangle(x, y, w, h);
    let _ = cr.fill();

    cr.set_source_rgba(pal.ink_mid.0, pal.ink_mid.1, pal.ink_mid.2, pal.ink_mid.3);
    cr.arc(win_right - 6.5, y + 5.5, 2.0, 0.0, std::f64::consts::TAU);
    let _ = cr.fill();

    let tx = x + 7.0;
    let tw = w - 14.0;
    cr.set_source_rgba(pal.ink_hi.0, pal.ink_hi.1, pal.ink_hi.2, pal.ink_hi.3);
    rounded_rect(cr, tx, y + 12.5, tw * 0.82, 3.4, 1.5);
    let _ = cr.fill();

    cr.set_source_rgba(pal.ink_mid.0, pal.ink_mid.1, pal.ink_mid.2, pal.ink_mid.3);
    rounded_rect(cr, tx, y + 19.5, tw, 2.1, 1.0);
    let _ = cr.fill();
    rounded_rect(cr, tx, y + 23.8, tw * 0.74, 2.1, 1.0);
    let _ = cr.fill();

    cr.set_source_rgba(pal.accent.0, pal.accent.1, pal.accent.2, pal.accent.3);
    rounded_rect(cr, tx, y + 29.8, 17.0, 5.2, 2.6);
    let _ = cr.fill();
    cr.set_source_rgba(pal.ink_lo.0, pal.ink_lo.1, pal.ink_lo.2, pal.ink_lo.3 * 1.4);
    cr.arc(tx + 22.5, y + 32.4, 2.6, 0.0, std::f64::consts::TAU);
    let _ = cr.fill();

    cr.set_source_rgba(pal.card_bg.0, pal.card_bg.1, pal.card_bg.2, pal.card_bg.3);
    rounded_rect(cr, tx, y + 39.5, tw, 16.5, 3.2);
    let _ = cr.fill();
    cr.set_source_rgba(pal.ink_mid.0, pal.ink_mid.1, pal.ink_mid.2, pal.ink_mid.3);
    rounded_rect(cr, tx + 4.0, y + 44.0, tw * 0.56, 2.2, 1.0);
    let _ = cr.fill();
    rounded_rect(cr, tx + 4.0, y + 49.5, tw * 0.42, 2.0, 1.0);
    let _ = cr.fill();
}

fn rounded_rect(cr: &cairo::Context, x: f64, y: f64, width: f64, height: f64, radius: f64) {
    let rad = radius.min(width * 0.5).min(height * 0.5);
    cr.new_sub_path();
    cr.arc(x + width - rad, y + rad, rad, -FRAC_PI_2, 0.0);
    cr.arc(x + width - rad, y + height - rad, rad, 0.0, FRAC_PI_2);
    cr.arc(
        x + rad,
        y + height - rad,
        rad,
        FRAC_PI_2,
        std::f64::consts::PI,
    );
    cr.arc(x + rad, y + rad, rad, std::f64::consts::PI, 3.0 * FRAC_PI_2);
    cr.close_path();
}
