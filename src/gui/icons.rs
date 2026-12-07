use crate::gui::theme::focus_ring_color;
use egui::{
    Color32, CornerRadius, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo,
};

/// Minimal vector outline icons used across the workspace and keycap badges.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Keyboard,
    Layers,
    Devices,
    Test,
    Sun,
    Moon,
    More,
    Undo,
    Save,
    Plus,
    ArrowLeft,
    ArrowRight,
    ChevronDown,
    ChevronRight,
    Check,
    Close,
    Search,
    Edit,
    Trash,
    Settings,
    Help,
    Lock,
    Refresh,
    Copy,
}

/// Renders an outline icon inside `rect` using restrained 24x24 vector strokes.
pub fn draw(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let side = rect.width().min(rect.height()).max(1.0);
    let box_rect = Rect::from_center_size(rect.center(), Vec2::splat(side));
    let stroke_w = (side * 0.085).clamp(1.25, 2.2);
    let stroke = Stroke::new(stroke_w, color);

    let p = |x: f32, y: f32| -> Pos2 {
        Pos2::new(
            box_rect.min.x + (x / 24.0) * side,
            box_rect.min.y + (y / 24.0) * side,
        )
    };
    let r_scale = |r: f32| (r / 24.0) * side;

    match icon {
        Icon::Keyboard => {
            painter.rect_stroke(
                Rect::from_min_max(p(2.5, 5.5), p(21.5, 18.5)),
                CornerRadius::same((side * 0.1).round().clamp(1.0, 4.0) as u8),
                stroke,
                StrokeKind::Middle,
            );
            for x in [6.5, 10.2, 13.8, 17.5] {
                painter.line_segment([p(x - 0.6, 9.5), p(x + 0.6, 9.5)], stroke);
            }
            for x in [7.5, 12.0, 16.5] {
                painter.line_segment([p(x - 0.6, 12.5), p(x + 0.6, 12.5)], stroke);
            }
            painter.line_segment([p(7.5, 15.5), p(16.5, 15.5)], stroke);
        }
        Icon::Layers => {
            painter.add(Shape::closed_line(
                vec![p(12.0, 3.5), p(21.0, 8.2), p(12.0, 13.0), p(3.0, 8.2)],
                stroke,
            ));
            painter.line(vec![p(3.0, 12.2), p(12.0, 17.0), p(21.0, 12.2)], stroke);
            painter.line(vec![p(3.0, 16.2), p(12.0, 21.0), p(21.0, 16.2)], stroke);
        }
        Icon::Devices => {
            painter.rect_stroke(
                Rect::from_min_max(p(3.0, 4.5), p(21.0, 15.5)),
                CornerRadius::same((side * 0.08).round().clamp(1.0, 3.0) as u8),
                stroke,
                StrokeKind::Middle,
            );
            painter.line_segment([p(12.0, 15.5), p(12.0, 19.0)], stroke);
            painter.line_segment([p(8.0, 19.0), p(16.0, 19.0)], stroke);
        }
        Icon::Test => {
            painter.line(
                vec![
                    p(2.5, 12.0),
                    p(6.5, 12.0),
                    p(9.5, 5.5),
                    p(14.5, 18.5),
                    p(17.5, 12.0),
                    p(21.5, 12.0),
                ],
                stroke,
            );
        }
        Icon::Sun => {
            painter.circle_stroke(p(12.0, 12.0), r_scale(4.2), stroke);
            for i in 0..8 {
                let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (sin, cos) = angle.sin_cos();
                painter.line_segment(
                    [
                        p(12.0 + cos * 7.2, 12.0 + sin * 7.2),
                        p(12.0 + cos * 9.5, 12.0 + sin * 9.5),
                    ],
                    stroke,
                );
            }
        }
        Icon::Moon => {
            let pts = arc_points(p, 12.0, 12.0, 8.2, -0.35, 3.85, 18)
                .into_iter()
                .chain(arc_points(p, 15.2, 8.8, 5.8, 2.75, 0.72, 12))
                .collect();
            painter.add(Shape::closed_line(pts, stroke));
        }
        Icon::More => {
            let dot_r = r_scale(1.35).max(1.2);
            for x in [6.0, 12.0, 18.0] {
                painter.circle_filled(p(x, 12.0), dot_r, color);
            }
        }
        Icon::Undo => {
            painter.line(vec![p(8.5, 4.5), p(4.0, 8.5), p(8.5, 12.5)], stroke);
            painter.line(
                vec![
                    p(4.0, 8.5),
                    p(13.5, 8.5),
                    p(16.8, 9.4),
                    p(18.8, 11.4),
                    p(19.5, 13.8),
                    p(18.6, 16.4),
                    p(16.4, 18.2),
                    p(13.5, 19.0),
                    p(8.5, 19.0),
                ],
                stroke,
            );
        }
        Icon::Save => {
            painter.add(Shape::closed_line(
                vec![
                    p(4.5, 4.0),
                    p(16.8, 4.0),
                    p(20.0, 7.2),
                    p(20.0, 20.0),
                    p(4.5, 20.0),
                ],
                stroke,
            ));
            painter.line(
                vec![p(8.0, 4.0), p(8.0, 8.5), p(15.0, 8.5), p(15.0, 4.0)],
                stroke,
            );
            painter.line(
                vec![p(7.5, 20.0), p(7.5, 13.5), p(17.0, 13.5), p(17.0, 20.0)],
                stroke,
            );
        }
        Icon::Plus => {
            painter.line_segment([p(12.0, 5.0), p(12.0, 19.0)], stroke);
            painter.line_segment([p(5.0, 12.0), p(19.0, 12.0)], stroke);
        }
        Icon::ArrowLeft => {
            painter.line_segment([p(19.0, 12.0), p(5.0, 12.0)], stroke);
            painter.line(vec![p(11.0, 6.0), p(5.0, 12.0), p(11.0, 18.0)], stroke);
        }
        Icon::ArrowRight => {
            painter.line_segment([p(5.0, 12.0), p(19.0, 12.0)], stroke);
            painter.line(vec![p(13.0, 6.0), p(19.0, 12.0), p(13.0, 18.0)], stroke);
        }
        Icon::ChevronDown => {
            painter.line(vec![p(6.0, 9.0), p(12.0, 15.0), p(18.0, 9.0)], stroke);
        }
        Icon::ChevronRight => {
            painter.line(vec![p(9.0, 6.0), p(15.0, 12.0), p(9.0, 18.0)], stroke);
        }
        Icon::Check => {
            painter.line(vec![p(5.0, 12.5), p(9.5, 17.0), p(19.0, 7.5)], stroke);
        }
        Icon::Close => {
            painter.line_segment([p(6.0, 6.0), p(18.0, 18.0)], stroke);
            painter.line_segment([p(18.0, 6.0), p(6.0, 18.0)], stroke);
        }
        Icon::Search => {
            painter.circle_stroke(p(10.5, 10.5), r_scale(6.0), stroke);
            painter.line_segment([p(15.0, 15.0), p(20.0, 20.0)], stroke);
        }
        Icon::Edit => {
            painter.add(Shape::closed_line(
                vec![
                    p(16.5, 3.8),
                    p(20.2, 7.5),
                    p(8.5, 19.2),
                    p(4.0, 20.0),
                    p(4.8, 15.5),
                ],
                stroke,
            ));
            painter.line_segment([p(14.0, 6.3), p(17.7, 10.0)], stroke);
        }
        Icon::Trash => {
            painter.line_segment([p(4.0, 7.0), p(20.0, 7.0)], stroke);
            painter.line(
                vec![p(9.0, 7.0), p(9.0, 4.2), p(15.0, 4.2), p(15.0, 7.0)],
                stroke,
            );
            painter.line(
                vec![p(6.0, 7.0), p(7.2, 19.8), p(16.8, 19.8), p(18.0, 7.0)],
                stroke,
            );
            painter.line_segment([p(10.0, 10.8), p(10.0, 16.4)], stroke);
            painter.line_segment([p(14.0, 10.8), p(14.0, 16.4)], stroke);
        }
        Icon::Settings => {
            painter.circle_stroke(p(12.0, 12.0), r_scale(2.8), stroke);
            let teeth = 8;
            let mut pts = Vec::with_capacity(teeth * 4);
            for i in 0..teeth {
                let base = (i as f32) * std::f32::consts::TAU / (teeth as f32);
                let step = std::f32::consts::TAU / (teeth as f32);
                for (offset, radius) in [
                    (-step * 0.28, 6.2),
                    (-step * 0.14, 8.6),
                    (step * 0.14, 8.6),
                    (step * 0.28, 6.2),
                ] {
                    let (sin, cos) = (base + offset).sin_cos();
                    pts.push(p(12.0 + cos * radius, 12.0 + sin * radius));
                }
            }
            painter.add(Shape::closed_line(pts, stroke));
        }
        Icon::Help => {
            painter.circle_stroke(p(12.0, 12.0), r_scale(9.0), stroke);
            painter.line(
                vec![
                    p(9.4, 9.3),
                    p(10.3, 7.7),
                    p(12.0, 7.2),
                    p(13.9, 7.8),
                    p(14.6, 9.4),
                    p(13.8, 10.9),
                    p(12.0, 12.0),
                    p(12.0, 13.7),
                ],
                stroke,
            );
            painter.circle_filled(p(12.0, 16.7), r_scale(1.05).max(1.0), color);
        }
        Icon::Lock => {
            painter.rect_stroke(
                Rect::from_min_max(p(5.0, 10.8), p(19.0, 20.0)),
                CornerRadius::same((side * 0.08).round().clamp(1.0, 3.0) as u8),
                stroke,
                StrokeKind::Middle,
            );
            let mut shackle = vec![p(8.0, 10.8), p(8.0, 7.8)];
            shackle.extend(arc_points(p, 12.0, 7.8, 4.0, std::f32::consts::PI, 0.0, 10));
            shackle.push(p(16.0, 10.8));
            painter.line(shackle, stroke);
        }
        Icon::Refresh => {
            let arc = arc_points(p, 12.0, 12.0, 7.5, -0.55, 4.15, 22);
            painter.line(arc, stroke);
            painter.line(vec![p(19.2, 4.8), p(19.2, 9.4), p(14.6, 9.4)], stroke);
        }
        Icon::Copy => {
            let radius = (side * 0.08).round().clamp(1.0, 3.0) as u8;
            painter.rect_stroke(
                Rect::from_min_max(p(9.0, 9.0), p(20.0, 20.0)),
                CornerRadius::same(radius),
                stroke,
                StrokeKind::Middle,
            );
            painter.line(
                vec![
                    p(5.5, 15.0),
                    p(4.0, 15.0),
                    p(4.0, 4.0),
                    p(15.0, 4.0),
                    p(15.0, 5.5),
                ],
                stroke,
            );
        }
    }
}

/// Accessible icon-only button with a 34x34 pt touch target, tooltip, and keyboard focus outline.
#[allow(dead_code)]
pub fn icon_button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let touch_size = Vec2::splat(ui.spacing().interact_size.y.clamp(32.0, 36.0));
    let (rect, response) = ui.allocate_exact_size(touch_size, Sense::click());
    let enabled = ui.is_enabled();

    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));

    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        let fill = if !enabled {
            Color32::TRANSPARENT
        } else if response.is_pointer_button_down_on() {
            visuals.bg_fill
        } else if response.hovered() {
            visuals.weak_bg_fill
        } else {
            Color32::TRANSPARENT
        };
        let border = if enabled && (response.hovered() || response.is_pointer_button_down_on()) {
            visuals.bg_stroke
        } else {
            Stroke::NONE
        };

        if fill != Color32::TRANSPARENT || border != Stroke::NONE {
            ui.painter().rect(
                rect,
                CornerRadius::same(9),
                fill,
                border,
                StrokeKind::Inside,
            );
        }

        if response.has_focus() {
            ui.painter().rect_stroke(
                rect.expand(1.5),
                CornerRadius::same(10),
                Stroke::new(1.5, focus_ring_color(ui.visuals())),
                StrokeKind::Outside,
            );
        }

        let icon_color = if enabled {
            visuals.fg_stroke.color
        } else {
            visuals.fg_stroke.color.gamma_multiply(0.42)
        };
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(16.0));
        draw(ui.painter(), icon_rect, icon, icon_color);
    }

    response.on_hover_text(label)
}

fn arc_points<'a>(
    p: impl Fn(f32, f32) -> Pos2 + 'a,
    cx: f32,
    cy: f32,
    r: f32,
    start_angle: f32,
    end_angle: f32,
    steps: usize,
) -> Vec<Pos2> {
    (0..=steps)
        .map(|i| {
            let t = (i as f32) / (steps as f32);
            let angle = start_angle + (end_angle - start_angle) * t;
            let (sin, cos) = angle.sin_cos();
            p(cx + cos * r, cy + sin * r)
        })
        .collect()
}
