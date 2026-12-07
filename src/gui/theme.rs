use egui::{
    Color32, CornerRadius, FontFamily, FontId, Stroke, Style, TextStyle, Theme, Visuals,
    style::{Selection, WidgetVisuals, Widgets},
};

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
                tray_fill: Color32::from_rgb(13, 16, 21),
                tray_stroke: Color32::from_rgb(44, 52, 64),
                cap_fill: Color32::from_rgb(33, 39, 49),
                cap_hover_fill: Color32::from_rgb(43, 51, 64),
                cap_skirt: Color32::from_rgb(20, 24, 31),
                cap_stroke: Color32::from_rgb(63, 74, 90),
                legend_text: Color32::from_rgb(230, 237, 243),
                selected_fill: Color32::from_rgb(19, 53, 71),
                selected_stroke: Color32::from_rgb(56, 189, 248),
                remapped_fill: Color32::from_rgb(48, 39, 22),
                remapped_stroke: Color32::from_rgb(245, 158, 11),
                remapped_badge_bg: Color32::from_rgb(78, 53, 15),
                remapped_badge_fg: Color32::from_rgb(253, 224, 138),
                hold_fill: Color32::from_rgb(38, 31, 61),
                hold_stroke: Color32::from_rgb(167, 139, 250),
                hold_badge_bg: Color32::from_rgb(58, 43, 98),
                hold_badge_fg: Color32::from_rgb(221, 214, 254),
                live_fill: Color32::from_rgb(16, 62, 46),
                live_stroke: Color32::from_rgb(52, 211, 153),
                live_badge_fg: Color32::from_rgb(167, 243, 208),
                protected_fill: Color32::from_rgb(30, 34, 42),
                protected_stroke: Color32::from_rgb(92, 102, 118),
                protected_badge_fg: Color32::from_rgb(156, 168, 186),
            }
        } else {
            Self {
                tray_fill: Color32::from_rgb(226, 232, 240),
                tray_stroke: Color32::from_rgb(184, 196, 210),
                cap_fill: Color32::from_rgb(255, 255, 255),
                cap_hover_fill: Color32::from_rgb(241, 245, 249),
                cap_skirt: Color32::from_rgb(203, 213, 225),
                cap_stroke: Color32::from_rgb(148, 163, 184),
                legend_text: Color32::from_rgb(15, 23, 42),
                selected_fill: Color32::from_rgb(224, 242, 254),
                selected_stroke: Color32::from_rgb(2, 132, 199),
                remapped_fill: Color32::from_rgb(254, 243, 199),
                remapped_stroke: Color32::from_rgb(180, 83, 9),
                remapped_badge_bg: Color32::from_rgb(253, 230, 138),
                remapped_badge_fg: Color32::from_rgb(120, 53, 15),
                hold_fill: Color32::from_rgb(237, 233, 254),
                hold_stroke: Color32::from_rgb(109, 40, 217),
                hold_badge_bg: Color32::from_rgb(221, 214, 254),
                hold_badge_fg: Color32::from_rgb(76, 29, 149),
                live_fill: Color32::from_rgb(209, 250, 229),
                live_stroke: Color32::from_rgb(5, 150, 105),
                live_badge_fg: Color32::from_rgb(6, 95, 70),
                protected_fill: Color32::from_rgb(241, 245, 249),
                protected_stroke: Color32::from_rgb(148, 163, 184),
                protected_badge_fg: Color32::from_rgb(71, 85, 105),
            }
        }
    }
}

pub fn install_theme_and_styles(ctx: &egui::Context) {
    ctx.set_visuals_of(Theme::Dark, dark_visuals());
    ctx.set_visuals_of(Theme::Light, light_visuals());
    ctx.all_styles_mut(configure_style);
}

fn configure_style(style: &mut Style) {
    style.text_styles = [
        (
            TextStyle::Heading,
            FontId::new(20.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(14.5, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(14.5, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(13.5, FontFamily::Monospace),
        ),
        (
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        ),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.animation_time = 0.12;
}

fn dark_visuals() -> Visuals {
    let mut v = Visuals::dark();
    v.panel_fill = Color32::from_rgb(20, 23, 28); // Omarchy graphite
    v.window_fill = Color32::from_rgb(28, 33, 40); // Elevated slate
    v.extreme_bg_color = Color32::from_rgb(14, 17, 21); // Recessed field
    v.faint_bg_color = Color32::from_rgb(25, 30, 37);
    v.window_stroke = Stroke::new(1.0, Color32::from_rgb(48, 57, 70));
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    v.hyperlink_color = Color32::from_rgb(56, 189, 248);
    v.warn_fg_color = Color32::from_rgb(251, 191, 36);
    v.error_fg_color = Color32::from_rgb(248, 113, 113);
    v.selection = Selection {
        bg_fill: Color32::from_rgb(14, 116, 144),
        stroke: Stroke::new(1.5, Color32::from_rgb(240, 249, 255)),
    };
    v.widgets = Widgets {
        noninteractive: WidgetVisuals {
            weak_bg_fill: Color32::from_rgb(28, 33, 40),
            bg_fill: Color32::from_rgb(28, 33, 40),
            bg_stroke: Stroke::new(1.0, Color32::from_rgb(48, 57, 70)),
            fg_stroke: Stroke::new(1.0, Color32::from_rgb(214, 222, 232)),
            corner_radius: CornerRadius::same(6),
            expansion: 0.0,
        },
        inactive: WidgetVisuals {
            weak_bg_fill: Color32::from_rgb(38, 45, 55),
            bg_fill: Color32::from_rgb(44, 52, 64),
            bg_stroke: Stroke::new(1.0, Color32::from_rgb(60, 70, 86)),
            fg_stroke: Stroke::new(1.0, Color32::from_rgb(226, 232, 240)),
            corner_radius: CornerRadius::same(6),
            expansion: 0.0,
        },
        hovered: WidgetVisuals {
            weak_bg_fill: Color32::from_rgb(49, 58, 71),
            bg_fill: Color32::from_rgb(56, 66, 80),
            bg_stroke: Stroke::new(1.0, Color32::from_rgb(56, 189, 248)),
            fg_stroke: Stroke::new(1.5, Color32::from_rgb(248, 250, 252)),
            corner_radius: CornerRadius::same(6),
            expansion: 0.0,
        },
        active: WidgetVisuals {
            weak_bg_fill: Color32::from_rgb(21, 78, 99),
            bg_fill: Color32::from_rgb(14, 116, 144),
            bg_stroke: Stroke::new(1.5, Color32::from_rgb(125, 211, 252)),
            fg_stroke: Stroke::new(1.5, Color32::from_rgb(248, 250, 252)),
            corner_radius: CornerRadius::same(6),
            expansion: 0.0,
        },
        open: WidgetVisuals {
            weak_bg_fill: Color32::from_rgb(43, 52, 64),
            bg_fill: Color32::from_rgb(48, 58, 72),
            bg_stroke: Stroke::new(1.0, Color32::from_rgb(56, 189, 248)),
            fg_stroke: Stroke::new(1.0, Color32::from_rgb(248, 250, 252)),
            corner_radius: CornerRadius::same(6),
            expansion: 0.0,
        },
    };
    v
}

fn light_visuals() -> Visuals {
    let mut v = Visuals::light();
    v.panel_fill = Color32::from_rgb(241, 245, 249);
    v.window_fill = Color32::from_rgb(255, 255, 255);
    v.extreme_bg_color = Color32::from_rgb(226, 232, 240);
    v.faint_bg_color = Color32::from_rgb(233, 238, 245);
    v.window_stroke = Stroke::new(1.0, Color32::from_rgb(203, 213, 225));
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    v.hyperlink_color = Color32::from_rgb(2, 132, 199);
    v.warn_fg_color = Color32::from_rgb(180, 83, 9);
    v.error_fg_color = Color32::from_rgb(185, 28, 28);
    v.selection = Selection {
        bg_fill: Color32::from_rgb(3, 105, 161),
        stroke: Stroke::new(1.5, Color32::from_rgb(255, 255, 255)),
    };
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(255, 255, 255);
    v.widgets.inactive.bg_fill = Color32::from_rgb(226, 232, 240);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(203, 213, 225));
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(15, 23, 42));
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(2, 132, 199));
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(30, 41, 59));
    v
}

pub fn primary_button(ui: &egui::Ui, label: &str) -> egui::Button<'static> {
    let selection = ui.visuals().selection;
    egui::Button::new(egui::RichText::new(label).color(selection.stroke.color))
        .fill(selection.bg_fill)
        .stroke(Stroke::new(1.0, selection.bg_fill))
}
