//! A line of text drawn from whole pixels.
//!
//! GPUI places glyphs on quarter pixels, so text centred in an odd width comes out half a pixel off and
//! smeared over two columns. Chromium rounds the line to a whole pixel, halves up: this element does the
//! same. It takes the font, size and color from the text style of its parent.

use gpui_kit::{
    px, App, Bounds, Corners, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels,
    Point, Rgba, ShapedLine, SharedString, Size, Style, TextOverflow, Window,
};

use crate::art::Gallery;

pub struct Label {
    content: SharedString,
    /// Centred on the left edge of its box, as CSS `translate: -50% 0` does: on a half pixel when the
    /// line is an odd number of pixels wide, which GPUI's whole-pixel layout cannot place.
    centred: bool,
    /// CSS `letter-spacing`: room after every letter, the last one too.
    spacing: f32,
}

pub fn label(content: impl Into<SharedString>) -> Label {
    Label { content: content.into(), centred: false, spacing: 0. }
}

pub fn label_centred(content: impl Into<SharedString>) -> Label {
    Label { content: content.into(), centred: true, spacing: 0. }
}

/// A line with room after every letter.
pub fn label_spaced(content: impl Into<SharedString>, spacing: f32) -> Label {
    Label { content: content.into(), centred: false, spacing }
}

pub struct Shaped {
    line: ShapedLine,
    height: Pixels,
}

fn shape(content: &SharedString, window: &mut Window) -> ShapedLine {
    let style = window.text_style();
    let size = style.font_size.to_pixels(window.rem_size());
    let run = style.to_run(content.len());
    window.text_system().shape_line(content.clone(), size, &[run], None)
}

impl Element for Label {
    type RequestLayoutState = Shaped;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Shaped) {
        let line = shape(&self.content, window);
        let height = window.text_style().line_height_in_pixels(window.rem_size());
        let mut style = Style::default();
        let letters = self.content.chars().count() as f32;
        style.size.width = (line.width + px(self.spacing * letters)).into();
        style.size.height = height.into();
        // A line that may be cut with an ellipsis shrinks below its width; any other keeps it, even in a
        // box of no width that centres it.
        if window.text_style().text_overflow.is_some() {
            style.flex_shrink = 1.;
            style.min_size.width = px(0.).into();
        } else {
            style.flex_shrink = 0.;
        }
        (window.request_layout(style, [], cx), Shaped { line, height })
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _shaped: &mut Shaped,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        shaped: &mut Shaped,
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if cfg!(debug_assertions) && std::env::var_os("STENTOR_NOTEXT").is_some() {
            return;
        }
        let room = f32::from(bounds.size.width);
        let mut line = &shaped.line;
        let cut;
        // The layout rounds a box to whole pixels and can take up to a pixel off a line that fits: only
        // a line longer than that is cut.
        if f32::from(line.width) > room + 1. {
            if let Some(TextOverflow::Truncate(ellipsis)) = window.text_style().text_overflow {
                cut = truncate(&self.content, &ellipsis, room, window);
                line = &cut;
            }
        }
        let mut origin = bounds.origin;
        if self.centred {
            origin.x -= shaped.line.width / 2.;
        }
        paint_line(line, origin, shaped.height, self.spacing, window, cx);
    }
}

/// Paints a shaped line from `origin`, a whole pixel, as Chromium would draw it.
fn paint_line(
    line: &ShapedLine,
    origin: Point<Pixels>,
    height: Pixels,
    spacing: f32,
    window: &mut Window,
    cx: &mut App,
) {
    let style = window.text_style();
    let scale = window.scale_factor();
    let color: Rgba = style.color.into();
    let color = [color.r, color.g, color.b, color.a].map(|c| (c * 255.).round() as u8);
    // Skia places a line on quarters of a pixel across, and on whole pixels down.
    let x = (f32::from(origin.x) * scale * 4. + 0.5).floor() / 4.;
    let (whole, quarter) = (x.floor(), x - x.floor());
    // Blink rounds the font's ascent and descent, then gives the line's leading to the top half first,
    // rounded down (`CalculateLeadingSpace`).
    let ascent = (f32::from(line.ascent) * scale).round();
    let descent = (f32::from(line.descent) * scale).round();
    let leading = (f32::from(height) * scale).round() - ascent - descent;
    let y = (f32::from(origin.y) * scale).round() + ((leading + 1.) / 2.).floor() + ascent;
    let glyphs: Vec<(u16, f32)> = line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .enumerate()
        .map(|(i, g)| (g.id.0 as u16, quarter + (f32::from(g.position.x) + spacing * i as f32) * scale))
        .collect();
    let size = f32::from(line.font_size) * scale;
    let key = (
        format!("{}\u{0}{}\u{0}{spacing}", line.text, (quarter * 4.) as u8),
        (size * 64.).round() as u32,
        color,
    );
    let Some(text) = cx.global_mut::<Gallery>().text(key, &glyphs) else {
        return;
    };
    let at = Bounds::new(
        Point::new(px((whole + text.left as f32) / scale), px((y + text.top as f32) / scale)),
        Size::new(px(text.w as f32 / scale), px(text.h as f32 / scale)),
    );
    let _ = window.paint_image(at, at, Corners::default(), text.image, 0, false);
    if let Some(strike) = style.strikethrough {
        // Chromium's line-through: a pixel thick, its top 3/8 of the ascent above the baseline.
        let thickness = f32::from(strike.thickness).max(1.);
        let top = (y - (ascent * 3. / 8.).round()) / scale;
        window.paint_quad(gpui_kit::fill(
            Bounds::new(Point::new(px(whole / scale), px(top)), Size::new(line.width, px(thickness))),
            strike.color.unwrap_or(style.color),
        ));
    }
}

/// The longest start of `content` that fits in `room` together with the ellipsis.
fn truncate(content: &str, ellipsis: &str, room: f32, window: &mut Window) -> ShapedLine {
    let mut end = content.len();
    loop {
        let candidate: SharedString = format!("{}{ellipsis}", &content[..end]).into();
        let line = shape(&candidate, window);
        if f32::from(line.width) <= room + 0.01 || end == 0 {
            return line;
        }
        end = content[..end].char_indices().last().map_or(0, |(i, _)| i);
    }
}
