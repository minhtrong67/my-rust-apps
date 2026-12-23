use crate::settings::{Backdrop, Config, ThemeChoice};
use gpui_kit::{
    component::{Theme, ThemeMode},
    *,
};

pub const ACCENTS: &[u32] = &[
    0x0F6CBD, 0x8764B8, 0xC239B3, 0xD13438, 0xCA5010, 0x107C10, 0x038387, 0x5D5A58,
];

pub fn apply(config: &Config, window: &mut Window, cx: &mut App) {
    let dark = match config.theme {
        ThemeChoice::Dark => true,
        ThemeChoice::Light => false,
        ThemeChoice::System => matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    };
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);

    let accent: Hsla = rgb(config.accent).into();
    // `update` keeps the component tokens in step with the colors edited here.
    Theme::update(cx, |theme| {
        // Neutral Fluent surfaces: canvas, chrome and cards as three close greys.
        let grey = |v: u32| -> Hsla { rgb(v).into() };
        let (background, chrome, popover, border, foreground, muted, muted_fg, hover) = if dark {
            (
                grey(0x1C1C1C),
                grey(0x252525),
                grey(0x2C2C2C),
                grey(0x383838),
                grey(0xF5F5F5),
                grey(0x333333),
                grey(0xA6A6A6),
                grey(0x363636),
            )
        } else {
            (
                grey(0xF3F3F3),
                grey(0xFBFBFB),
                grey(0xFFFFFF),
                grey(0xE3E3E3),
                grey(0x1B1B1B),
                grey(0xEAEAEA),
                grey(0x616161),
                grey(0xEBEBEB),
            )
        };
        theme.background = background;
        theme.foreground = foreground;
        theme.title_bar = chrome;
        theme.sidebar = chrome;
        theme.popover = popover;
        theme.secondary = popover;
        theme.border = border;
        theme.muted = muted;
        theme.muted_foreground = muted_fg;
        theme.accent = hover;
        theme.primary = accent;
        theme.primary_hover = accent.opacity(0.9);
        theme.primary_active = accent.opacity(0.8);
        theme.primary_foreground = white();
        theme.ring = accent;
        theme.slider_bar = accent;
        theme.slider_thumb = white();
        theme.button_primary = accent;
        theme.button_primary_hover = accent.opacity(0.9);
        theme.button_primary_active = accent.opacity(0.8);
        theme.button_primary_foreground = white();
        theme.radius = px(6.);
        theme.radius_lg = px(10.);

        if config.backdrop == Backdrop::Mica {
            theme.background = background.opacity(0.72);
            theme.title_bar = chrome.opacity(0.55);
            theme.sidebar = chrome.opacity(0.7);
        }
    });

    window.set_background_appearance(match config.backdrop {
        Backdrop::Solid => WindowBackgroundAppearance::Opaque,
        Backdrop::Mica => WindowBackgroundAppearance::MicaBackdrop,
    });
    cx.refresh_windows();
}
