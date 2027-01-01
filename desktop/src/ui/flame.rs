//! The flame beside the number of days in a row.

use gpui::{IntoElement, PathBuilder, canvas, point, prelude::*, px, rgb};

const COLOR: u32 = 0xf4511e;
/// The outline on a 24-unit grid: where it starts, then two control points and an end per curve.
const START: (f32, f32) = (12., 22.);
const CURVES: [[(f32, f32); 3]; 7] = [
    [(16., 22.), (19., 19.3), (19., 15.4)],
    [(19., 11.8), (16.6, 10.), (15.4, 7.5)],
    [(14.9, 9.4), (13.8, 10.5), (12.5, 11.)],
    [(13., 7.8), (11.5, 4.6), (9., 2.)],
    [(9.2, 5.3), (7.4, 7.7), (6., 9.6)],
    [(4.8, 11.2), (5., 12.6), (5., 15.4)],
    [(5., 19.3), (8., 22.), (12., 22.)],
];
/// What the outline fills of that grid.
const LEFT: f32 = 5.;
const TOP: f32 = 2.;
const WIDTH: f32 = 14.;
const HEIGHT: f32 = 20.;

pub fn flame(height: f32) -> impl IntoElement {
    let scale = height / HEIGHT;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let at = |(x, y): (f32, f32)| {
                bounds.origin + point(px((x - LEFT) * scale), px((y - TOP) * scale))
            };
            let mut path = PathBuilder::fill();
            path.move_to(at(START));
            for [a, b, end] in CURVES {
                path.cubic_bezier_to(at(end), at(a), at(b));
            }
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, rgb(COLOR));
            }
        },
    )
    .flex_none()
    .w(px(WIDTH * scale))
    .h(px(height))
}
