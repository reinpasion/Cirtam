use eframe::egui::{self, Color32, CornerRadius, Stroke, Theme};

#[cfg(windows)]
pub fn apply_title_bar(ctx: &egui::Context, window: &impl raw_window_handle::HasWindowHandle) {
    use raw_window_handle::RawWindowHandle;
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_TEXT_COLOR,
    };

    let Ok(window) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(handle) = window.as_raw() else {
        return;
    };
    let set_color = |attribute: u32, color: u32| {
        // The window handle is borrowed from eframe and both attributes take a COLORREF.
        unsafe {
            DwmSetWindowAttribute(
                handle.hwnd.get() as _,
                attribute,
                (&color as *const u32).cast(),
                size_of::<u32>() as u32,
            ) >= 0
        }
    };
    let colorref = |color: Color32| u32::from_le_bytes([color.r(), color.g(), color.b(), 0]);
    let visuals = ctx.style();
    let visuals = &visuals.visuals;
    if set_color(DWMWA_CAPTION_COLOR as u32, colorref(visuals.panel_fill))
        && !set_color(DWMWA_TEXT_COLOR as u32, colorref(visuals.text_color()))
    {
        // If DWM accepts only the background, restore the system color pair.
        set_color(DWMWA_CAPTION_COLOR as u32, DWMWA_COLOR_DEFAULT);
    }
}

/// Muted selection colors: (fill, text and accent drawn on that fill).
fn selection(theme: Theme) -> (Color32, Color32) {
    match theme {
        Theme::Dark => (
            Color32::from_rgb(38, 79, 120),
            Color32::from_rgb(190, 215, 245),
        ),
        Theme::Light => (
            Color32::from_rgb(173, 203, 235),
            Color32::from_rgb(20, 60, 130),
        ),
    }
}

/// Square corners, thin borders, compact spacing and a muted selection in both themes.
pub fn apply(ctx: &egui::Context) {
    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |style| {
            let (fill, accent) = selection(theme);
            let visuals = &mut style.visuals;
            visuals.selection.bg_fill = fill;
            visuals.selection.stroke = Stroke::new(1.0_f32, accent);
            visuals.window_corner_radius = CornerRadius::ZERO;
            visuals.menu_corner_radius = CornerRadius::ZERO;
            visuals.window_stroke.width = 1.0;
            visuals.window_shadow.blur = 8;
            visuals.window_shadow.spread = 0;
            visuals.popup_shadow.blur = 6;
            visuals.popup_shadow.spread = 0;
            let widgets = &mut visuals.widgets;
            for widget in [
                &mut widgets.noninteractive,
                &mut widgets.inactive,
                &mut widgets.hovered,
                &mut widgets.active,
                &mut widgets.open,
            ] {
                widget.corner_radius = CornerRadius::ZERO;
                widget.bg_stroke.width = 1.0;
                widget.expansion = 0.0;
            }
            style.spacing.item_spacing = egui::vec2(6.0, 3.0);
            style.spacing.button_padding = egui::vec2(6.0, 2.0);
            style.spacing.interact_size.y = 22.0;
            style.spacing.menu_margin = egui::Margin::symmetric(4, 3);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color32) -> f64 {
        let f = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_selection_and_dimmed_icons_stay_readable_in_both_themes() {
        let ctx = egui::Context::default();
        apply(&ctx);
        for theme in [Theme::Dark, Theme::Light] {
            let style = ctx.style_of(theme);
            let v = &style.visuals;
            let panel = v.panel_fill;
            assert!(contrast(v.text_color(), panel) >= 4.5, "{theme:?} text");
            assert!(
                contrast(v.selection.stroke.color, v.selection.bg_fill) >= 4.5,
                "{theme:?} selection"
            );
            // Toolbar dims unavailable icons to this fraction of the text color.
            let mix = |a: u8, b: u8| {
                (f32::from(a) * crate::app::DIM + f32::from(b) * (1.0 - crate::app::DIM)) as u8
            };
            let text = v.text_color();
            let blended = Color32::from_rgb(
                mix(text.r(), panel.r()),
                mix(text.g(), panel.g()),
                mix(text.b(), panel.b()),
            );
            assert!(contrast(blended, panel) >= 1.8, "{theme:?} dimmed icon");
        }
    }
}
