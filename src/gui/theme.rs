use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke, Style,
    TextStyle, Theme, Visuals,
    style::{Selection, WidgetVisuals, Widgets},
};
use std::sync::Arc;

const INTER_REGULAR_TTF: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");

/// Core Agora-inspired light palette tokens and matching dark counterparts.
pub mod tokens {
    use egui::Color32;

    // Light (Agora editorial reference)
    pub const LIGHT_WHITE: Color32 = Color32::from_rgb(255, 255, 255); // #FFFFFF
    pub const LIGHT_SURFACE: Color32 = Color32::from_rgb(247, 248, 250); // #F7F8FA
    pub const LIGHT_SURFACE_HOVER: Color32 = Color32::from_rgb(239, 241, 246);
    pub const LIGHT_BORDER: Color32 = Color32::from_rgb(230, 232, 237); // #E6E8ED
    pub const LIGHT_BORDER_STRONG: Color32 = Color32::from_rgb(203, 208, 219);
    pub const LIGHT_INK: Color32 = Color32::from_rgb(24, 32, 51); // #182033
    pub const LIGHT_MUTED: Color32 = Color32::from_rgb(104, 112, 132); // #687084

    // Shared brand / semantic accents
    pub const WARM_RED: Color32 = Color32::from_rgb(229, 84, 75); // #E5544B
    pub const WARM_RED_TEXT_LIGHT: Color32 = Color32::from_rgb(185, 48, 40);
    pub const RESERVED_GREEN: Color32 = Color32::from_rgb(79, 155, 116); // #4F9B74
    pub const RESERVED_GREEN_TEXT_LIGHT: Color32 = Color32::from_rgb(35, 94, 64);
    pub const QUIET_VIOLET_LIGHT: Color32 = Color32::from_rgb(124, 95, 211);
    pub const QUIET_VIOLET_TEXT_LIGHT: Color32 = Color32::from_rgb(82, 59, 153);

    // Dark counterpart
    pub const DARK_CANVAS: Color32 = Color32::from_rgb(17, 20, 27); // #11141B
    pub const DARK_SURFACE: Color32 = Color32::from_rgb(24, 28, 37); // #181C25
    pub const DARK_ELEVATED: Color32 = Color32::from_rgb(32, 37, 49);
    pub const DARK_ELEVATED_HOVER: Color32 = Color32::from_rgb(41, 47, 62);
    pub const DARK_RECESSED: Color32 = Color32::from_rgb(13, 16, 22);
    pub const DARK_BORDER: Color32 = Color32::from_rgb(43, 50, 66);
    pub const DARK_BORDER_STRONG: Color32 = Color32::from_rgb(74, 84, 108);
    pub const DARK_INK: Color32 = Color32::from_rgb(237, 240, 245); // #EDF0F5
    pub const DARK_MUTED: Color32 = Color32::from_rgb(147, 156, 176); // #939CB0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppTheme {
    Dark,
    Light,
}

impl AppTheme {
    pub fn to_egui(self) -> Theme {
        match self {
            Self::Dark => Theme::Dark,
            Self::Light => Theme::Light,
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }
}

/// Colors for drawing keycaps and state badges in the keyboard canvas.
pub struct KeycapPalette {
    pub tray_fill: Color32,
    pub tray_stroke: Color32,
    pub cap_fill: Color32,
    pub cap_hover_fill: Color32,
    pub cap_skirt: Color32,
    pub cap_stroke: Color32,
    pub legend_text: Color32,
    pub selected_fill: Color32,
    pub selected_stroke: Color32,
    pub remapped_fill: Color32,
    pub remapped_stroke: Color32,
    pub remapped_badge_bg: Color32,
    pub remapped_badge_fg: Color32,
    pub hold_fill: Color32,
    pub hold_stroke: Color32,
    pub hold_badge_bg: Color32,
    pub hold_badge_fg: Color32,
    pub live_fill: Color32,
    pub live_stroke: Color32,
    pub live_badge_fg: Color32,
    pub protected_fill: Color32,
    pub protected_stroke: Color32,
    pub protected_badge_fg: Color32,
}

impl KeycapPalette {
    pub fn from_visuals(visuals: &Visuals) -> Self {
        if visuals.dark_mode {
            Self {
                tray_fill: tokens::DARK_SURFACE,
                tray_stroke: tokens::DARK_BORDER,
                cap_fill: Color32::from_rgb(35, 41, 54),
                cap_hover_fill: Color32::from_rgb(44, 51, 66),
                cap_skirt: Color32::from_rgb(16, 19, 26),
                cap_stroke: Color32::from_rgb(56, 65, 84),
                legend_text: tokens::DARK_INK,
                selected_fill: Color32::from_rgb(40, 47, 63),
                selected_stroke: tokens::DARK_INK,
                remapped_fill: Color32::from_rgb(44, 32, 36),
                remapped_stroke: tokens::WARM_RED,
                remapped_badge_bg: Color32::from_rgb(76, 36, 40),
                remapped_badge_fg: Color32::from_rgb(252, 180, 174),
                hold_fill: Color32::from_rgb(35, 30, 52),
                hold_stroke: Color32::from_rgb(167, 139, 250),
                hold_badge_bg: Color32::from_rgb(55, 46, 84),
                hold_badge_fg: Color32::from_rgb(221, 214, 254),
                live_fill: Color32::from_rgb(23, 49, 38),
                live_stroke: Color32::from_rgb(91, 185, 138),
                live_badge_fg: Color32::from_rgb(167, 227, 195),
                protected_fill: Color32::from_rgb(26, 30, 40),
                protected_stroke: Color32::from_rgb(45, 52, 68),
                protected_badge_fg: tokens::DARK_MUTED,
            }
        } else {
            Self {
                tray_fill: tokens::LIGHT_SURFACE,
                tray_stroke: tokens::LIGHT_BORDER,
                cap_fill: tokens::LIGHT_WHITE,
                cap_hover_fill: Color32::from_rgb(250, 251, 253),
                cap_skirt: Color32::from_rgb(221, 225, 234),
                cap_stroke: Color32::from_rgb(218, 222, 230),
                legend_text: tokens::LIGHT_INK,
                selected_fill: Color32::from_rgb(249, 250, 253),
                selected_stroke: tokens::LIGHT_INK,
                remapped_fill: Color32::from_rgb(255, 251, 250),
                remapped_stroke: tokens::WARM_RED,
                remapped_badge_bg: Color32::from_rgb(253, 236, 235),
                remapped_badge_fg: tokens::WARM_RED_TEXT_LIGHT,
                hold_fill: Color32::from_rgb(246, 243, 253),
                hold_stroke: tokens::QUIET_VIOLET_LIGHT,
                hold_badge_bg: Color32::from_rgb(235, 229, 250),
                hold_badge_fg: tokens::QUIET_VIOLET_TEXT_LIGHT,
                live_fill: Color32::from_rgb(236, 247, 241),
                live_stroke: tokens::RESERVED_GREEN,
                live_badge_fg: tokens::RESERVED_GREEN_TEXT_LIGHT,
                protected_fill: Color32::from_rgb(243, 245, 248),
                protected_stroke: Color32::from_rgb(226, 229, 236),
                protected_badge_fg: tokens::LIGHT_MUTED,
            }
        }
    }
}

/// High-contrast keyboard focus outline color that stays visible in both themes.
pub fn focus_ring_color(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        tokens::DARK_INK
    } else {
        tokens::LIGHT_INK
    }
}

/// Installs embedded Inter typography, theme visuals, and spacing once on startup.
pub fn install_theme_and_styles(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_visuals_of(Theme::Dark, dark_visuals());
    ctx.set_visuals_of(Theme::Light, light_visuals());
    ctx.all_styles_mut(configure_style);
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "inter-regular".to_owned(),
        Arc::new(FontData::from_static(INTER_REGULAR_TTF)),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "inter-regular".to_owned());
    ctx.set_fonts(fonts);
}

fn configure_style(style: &mut Style) {
    style.text_styles = [
        (
            TextStyle::Heading,
            FontId::new(24.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(15.0, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(15.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(13.5, FontFamily::Monospace),
        ),
        (
            TextStyle::Small,
            FontId::new(13.0, FontFamily::Proportional),
        ),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.menu_margin = egui::Margin::same(8);
    style.spacing.window_margin = egui::Margin::same(16);
    style.spacing.interact_size.y = 32.0;
    style.animation_time = 0.14;
}

fn dark_visuals() -> Visuals {
    let mut v = Visuals::dark();
    v.panel_fill = tokens::DARK_CANVAS;
    v.window_fill = tokens::DARK_SURFACE;
    v.extreme_bg_color = tokens::DARK_RECESSED;
    v.faint_bg_color = tokens::DARK_ELEVATED;
    v.text_edit_bg_color = Some(Color32::from_rgb(20, 24, 33));
    v.weak_text_color = Some(tokens::DARK_MUTED);
    v.window_stroke = Stroke::new(1.0, tokens::DARK_BORDER);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(72),
    };
    v.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 14,
        spread: 0,
        color: Color32::from_black_alpha(80),
    };
    v.hyperlink_color = tokens::DARK_INK;
    v.warn_fg_color = Color32::from_rgb(245, 178, 72);
    v.error_fg_color = Color32::from_rgb(242, 118, 110);
    v.selection = Selection {
        bg_fill: Color32::from_rgb(52, 65, 94),
        stroke: Stroke::new(1.5, Color32::WHITE),
    };
    v.text_cursor.stroke = Stroke::new(2.0, tokens::DARK_INK);
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    v.widgets = Widgets {
        noninteractive: WidgetVisuals {
            weak_bg_fill: tokens::DARK_SURFACE,
            bg_fill: tokens::DARK_ELEVATED,
            bg_stroke: Stroke::new(1.0, tokens::DARK_BORDER),
            fg_stroke: Stroke::new(1.0, tokens::DARK_INK),
            corner_radius: CornerRadius::same(8),
            expansion: 0.0,
        },
        inactive: WidgetVisuals {
            weak_bg_fill: Color32::from_rgb(27, 32, 43),
            bg_fill: tokens::DARK_ELEVATED,
            bg_stroke: Stroke::new(1.0, tokens::DARK_BORDER),
            fg_stroke: Stroke::new(1.0, tokens::DARK_INK),
            corner_radius: CornerRadius::same(9),
            expansion: 0.0,
        },
        hovered: WidgetVisuals {
            weak_bg_fill: tokens::DARK_ELEVATED,
            bg_fill: tokens::DARK_ELEVATED_HOVER,
            bg_stroke: Stroke::new(1.0, tokens::DARK_BORDER_STRONG),
            fg_stroke: Stroke::new(1.5, Color32::WHITE),
            corner_radius: CornerRadius::same(9),
            expansion: 0.0,
        },
        active: WidgetVisuals {
            weak_bg_fill: tokens::DARK_ELEVATED_HOVER,
            bg_fill: Color32::from_rgb(52, 61, 80),
            bg_stroke: Stroke::new(1.5, tokens::DARK_INK),
            fg_stroke: Stroke::new(1.5, Color32::WHITE),
            corner_radius: CornerRadius::same(9),
            expansion: 0.0,
        },
        open: WidgetVisuals {
            weak_bg_fill: tokens::DARK_ELEVATED,
            bg_fill: tokens::DARK_ELEVATED_HOVER,
            bg_stroke: Stroke::new(1.0, tokens::DARK_MUTED),
            fg_stroke: Stroke::new(1.0, Color32::WHITE),
            corner_radius: CornerRadius::same(9),
            expansion: 0.0,
        },
    };
    v
}

fn light_visuals() -> Visuals {
    let mut v = Visuals::light();
    v.panel_fill = tokens::LIGHT_WHITE;
    v.window_fill = tokens::LIGHT_WHITE;
    v.extreme_bg_color = tokens::LIGHT_SURFACE;
    v.faint_bg_color = tokens::LIGHT_SURFACE;
    v.text_edit_bg_color = Some(tokens::LIGHT_WHITE);
    v.weak_text_color = Some(tokens::LIGHT_MUTED);
    v.window_stroke = Stroke::new(1.0, tokens::LIGHT_BORDER);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_shadow = Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(14),
    };
    v.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(16),
    };
    v.hyperlink_color = tokens::LIGHT_INK;
    v.warn_fg_color = Color32::from_rgb(168, 92, 12);
    v.error_fg_color = tokens::WARM_RED_TEXT_LIGHT;
    v.selection = Selection {
        bg_fill: tokens::LIGHT_INK,
        stroke: Stroke::new(1.5, tokens::LIGHT_WHITE),
    };
    v.text_cursor.stroke = Stroke::new(2.0, tokens::LIGHT_INK);
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    v.widgets = Widgets {
        noninteractive: WidgetVisuals {
            weak_bg_fill: tokens::LIGHT_SURFACE,
            bg_fill: tokens::LIGHT_WHITE,
            bg_stroke: Stroke::new(1.0, tokens::LIGHT_BORDER),
            fg_stroke: Stroke::new(1.0, tokens::LIGHT_INK),
            corner_radius: CornerRadius::same(8),
            expansion: 0.0,
        },
        inactive: WidgetVisuals {
            weak_bg_fill: tokens::LIGHT_WHITE,
            bg_fill: tokens::LIGHT_SURFACE,
            bg_stroke: Stroke::new(1.0, tokens::LIGHT_BORDER),
            fg_stroke: Stroke::new(1.0, tokens::LIGHT_INK),
            corner_radius: CornerRadius::same(9),
            expansion: 0.0,
        },
        hovered: WidgetVisuals {
            weak_bg_fill: tokens::LIGHT_SURFACE,
            bg_fill: tokens::LIGHT_SURFACE_HOVER,
            bg_stroke: Stroke::new(1.0, tokens::LIGHT_BORDER_STRONG),
            fg_stroke: Stroke::new(1.5, tokens::LIGHT_INK),
            corner_radius: CornerRadius::same(9),
            expansion: 0.0,
        },
        active: WidgetVisuals {
            weak_bg_fill: tokens::LIGHT_SURFACE_HOVER,
            bg_fill: tokens::LIGHT_BORDER,
            bg_stroke: Stroke::new(1.5, tokens::LIGHT_INK),
            fg_stroke: Stroke::new(1.5, tokens::LIGHT_INK),
            corner_radius: CornerRadius::same(9),
            expansion: 0.0,
        },
        open: WidgetVisuals {
            weak_bg_fill: tokens::LIGHT_SURFACE,
            bg_fill: tokens::LIGHT_SURFACE_HOVER,
            bg_stroke: Stroke::new(1.0, tokens::LIGHT_INK),
            fg_stroke: Stroke::new(1.0, tokens::LIGHT_INK),
            corner_radius: CornerRadius::same(9),
            expansion: 0.0,
        },
    };
    v
}

pub fn primary_button(ui: &egui::Ui, label: &str) -> egui::Button<'static> {
    let selection = ui.visuals().selection;
    egui::Button::new(egui::RichText::new(label).color(selection.stroke.color))
        .fill(selection.bg_fill)
        .stroke(Stroke::new(1.0, selection.bg_fill))
        .corner_radius(CornerRadius::same(18))
}
