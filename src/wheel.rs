//! 원형 메뉴의 상태·판정·그리기. 창과 드롭 이벤트는 platform에서 연결합니다.
use std::f32::consts::{PI, TAU};
use std::path::PathBuf;
use std::sync::LazyLock;

use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};
use ttf_parser::{Face, OutlineBuilder};

use crate::models::Operation;
use crate::resources::{FONT_REGULAR, FONT_SEMIBOLD};

pub const WIDTH: f32 = 380.0;
pub const HEIGHT: f32 = 420.0;
/// 원의 중심입니다. 가로·세로 좌표가 같습니다.
pub const CENTER: f32 = 190.0;
const INNER: f32 = 72.0;
const OUTER: f32 = 174.0;
const GAP: f32 = 0.018;
const CORNER: f32 = 8.0;
const LABEL_RADIUS: f32 = 124.0;

// ui/theme.slint와 같은 값입니다. 아래 테스트에서 일치 여부를 확인합니다.
const GROUND: u32 = 0x0D1626;
const RAISED: u32 = 0x20314F;
const TEXT: u32 = 0xF2F5FA;
const CITRUS: u32 = 0xFFAA5C;
const ON_CITRUS: u32 = 0x171D26;

#[derive(Default)]
pub struct Wheel {
    pub files: Vec<PathBuf>,
    pub operations: Vec<Operation>,
    pub hover: Option<usize>,
    /// 파일이 메뉴 위에 들어온 적이 있는지 나타냅니다.
    pub entered: bool,
}

impl Wheel {
    /// 논리 좌표가 가리키는 항목입니다. 중앙·항목 사이의 틈은 실행 영역이 아닙니다.
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let (x, y) = (x - CENTER, y - CENTER);
        if self.operations.is_empty() || !(INNER..=OUTER).contains(&x.hypot(y)) {
            return None;
        }
        let step = TAU / self.operations.len() as f32;
        let angle = (y.atan2(x) + PI / 2.0 + step / 2.0).rem_euclid(TAU);
        let index = ((angle / step) as usize).min(self.operations.len() - 1);
        let within = angle - index as f32 * step;
        (GAP..=step - GAP).contains(&within).then_some(index)
    }

    /// 강조 항목이 바뀌어 다시 그려야 하면 true를 반환합니다.
    pub fn point_at(&mut self, x: f32, y: f32) -> bool {
        let hover = self.hit(x, y);
        std::mem::replace(&mut self.hover, hover) != hover
    }

    pub fn hovered(&self) -> Option<Operation> {
        self.hover.and_then(|index| self.operations.get(index).copied())
    }

    fn hint(&self) -> &'static str {
        match (self.entered, self.files.is_empty(), self.hover) {
            (false, ..) => "파일을 메뉴 안으로 이동해 주세요",
            (_, true, _) => "이 PC에 저장된 파일만 변환할 수 있습니다",
            (.., Some(_)) => "마우스를 놓으면 실행합니다",
            _ => "원하는 형식 위로 이동하세요",
        }
    }

    pub fn render(&self, scale: f32) -> Pixmap {
        let size = |value: f32| (value * scale).round().max(1.0) as u32;
        let mut canvas = Canvas {
            pixmap: Pixmap::new(size(WIDTH), size(HEIGHT)).expect("메뉴 크기는 0보다 큽니다"),
            transform: Transform::from_scale(scale, scale),
        };
        // 완전히 투명한 픽셀은 드롭을 뒤 창으로 흘려보내므로 거의 보이지 않는 값으로 채웁니다.
        canvas.pixmap.fill(Color::from_rgba8(0, 0, 0, 1));
        // 로고의 감귤 단면처럼 껍질 테두리 안에 모서리가 둥근 과육 조각을 둡니다.
        let circle = PathBuilder::from_circle(CENTER, CENTER, OUTER + 6.0).expect("원");
        canvas.fill(&circle, GROUND);
        canvas.stroke(&circle, CITRUS, 3.0);
        let step = TAU / self.operations.len().max(1) as f32;
        for (index, operation) in self.operations.iter().enumerate() {
            let angle = index as f32 * step - PI / 2.0;
            let active = self.hover == Some(index);
            let color = if active { CITRUS } else { RAISED };
            let segment = segment(angle, step);
            canvas.fill(&segment, color);
            canvas.stroke(&segment, color, CORNER * 2.0);
            let (x, y) = (CENTER + LABEL_RADIUS * angle.cos(), CENTER + LABEL_RADIUS * angle.sin());
            canvas.text(operation.label, x, y, 14.0, if active { ON_CITRUS } else { TEXT }, true, 112.0);
        }
        if let Some(operation) = self.hovered() {
            canvas.text(operation.label, CENTER, CENTER - 16.0, 18.0, CITRUS, true, 124.0);
            canvas.text(operation.description, CENTER, CENTER + 16.0, 12.0, TEXT, false, 112.0);
        } else if !self.files.is_empty() {
            canvas.text(&format!("파일 {}개", self.files.len()), CENTER, CENTER, 16.0, TEXT, true, 124.0);
        } else {
            canvas.text("여기로 끌어오세요", CENTER, CENTER, 14.0, TEXT, true, 124.0);
        }
        // 양 끝이 둥근 선으로 안내 문구의 알약 모양 바탕을 그립니다.
        let mut pill = PathBuilder::new();
        pill.move_to(66.0, 400.0);
        pill.line_to(314.0, 400.0);
        canvas.stroke(&pill.finish().expect("선"), GROUND, 32.0);
        canvas.text(self.hint(), CENTER, 400.0, 12.0, TEXT, false, 264.0);
        canvas.pixmap
    }
}

/// 둥근 외곽선의 두께만큼 안쪽으로 줄인 조각 경로입니다.
fn segment(angle: f32, step: f32) -> Path {
    let mut path = PathBuilder::new();
    for (radius, direction) in [(OUTER - CORNER, 1.0), (INNER + CORNER, -1.0)] {
        let half = (step / 2.0 - (CORNER + 2.0) / radius).max(0.0);
        for point in 0..=40 {
            let angle = angle + direction * (2.0 * half * point as f32 / 40.0 - half);
            let (x, y) = (CENTER + radius * angle.cos(), CENTER + radius * angle.sin());
            if path.is_empty() { path.move_to(x, y) } else { path.line_to(x, y) }
        }
    }
    path.close();
    path.finish().expect("조각 경로")
}

struct Canvas {
    pixmap: Pixmap,
    transform: Transform,
}

fn paint(color: u32) -> Paint<'static> {
    let [_, red, green, blue] = color.to_be_bytes();
    let mut paint = Paint::default();
    paint.set_color_rgba8(red, green, blue, 255);
    paint
}

impl Canvas {
    fn fill(&mut self, path: &Path, color: u32) {
        self.pixmap.fill_path(path, &paint(color), FillRule::Winding, self.transform, None);
    }

    fn stroke(&mut self, path: &Path, color: u32, width: f32) {
        let stroke = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
        self.pixmap.stroke_path(path, &paint(color), &stroke, self.transform, None);
    }

    /// 지정한 중심에 가운데 정렬하고 너비를 넘으면 단어 단위로 줄을 바꿉니다.
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, text: &str, x: f32, y: f32, size: f32, color: u32, bold: bool, width: f32) {
        let font = if bold { &*SEMIBOLD } else { &*REGULAR };
        let mut lines: Vec<String> = Vec::new();
        for word in text.split(' ') {
            match lines.last_mut() {
                Some(line) if font.width(line, size) + font.width(" ", size) + font.width(word, size) <= width => {
                    line.push(' ');
                    line.push_str(word);
                }
                _ => lines.push(word.to_owned()),
            }
        }
        let line_height = size * 1.25;
        let first = y - line_height * (lines.len() as f32 - 1.0) / 2.0 + size * 0.36;
        for (index, line) in lines.iter().enumerate() {
            let left = x - font.width(line, size) / 2.0;
            if let Some(path) = font.outline(line, left, first + index as f32 * line_height, size) {
                self.fill(&path, color);
            }
        }
    }
}

struct Font(Face<'static>);

static REGULAR: LazyLock<Font> = LazyLock::new(|| Font::new(FONT_REGULAR));
static SEMIBOLD: LazyLock<Font> = LazyLock::new(|| Font::new(FONT_SEMIBOLD));

impl Font {
    fn new(data: &'static [u8]) -> Self {
        Self(Face::parse(data, 0).expect("포함된 Pretendard 폰트"))
    }

    fn advance(&self, character: char, size: f32) -> f32 {
        let units = self.0.glyph_index(character).and_then(|glyph| self.0.glyph_hor_advance(glyph)).unwrap_or(0);
        f32::from(units) * size / f32::from(self.0.units_per_em())
    }

    fn width(&self, text: &str, size: f32) -> f32 {
        text.chars().map(|character| self.advance(character, size)).sum()
    }

    fn outline(&self, text: &str, mut x: f32, y: f32, size: f32) -> Option<Path> {
        let mut outline = Outline { path: PathBuilder::new(), x, y, scale: size / f32::from(self.0.units_per_em()) };
        for character in text.chars() {
            outline.x = x;
            if let Some(glyph) = self.0.glyph_index(character) {
                self.0.outline_glyph(glyph, &mut outline);
            }
            x += self.advance(character, size);
        }
        outline.path.finish()
    }
}

struct Outline {
    path: PathBuilder,
    x: f32,
    y: f32,
    scale: f32,
}

impl Outline {
    fn map(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.scale, self.y - y * self.scale)
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.map(x, y);
        self.path.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.map(x, y);
        self.path.line_to(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let ((x1, y1), (x, y)) = (self.map(x1, y1), self.map(x, y));
        self.path.quad_to(x1, y1, x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let ((x1, y1), (x2, y2), (x, y)) = (self.map(x1, y1), self.map(x2, y2), self.map(x, y));
        self.path.cubic_to(x1, y1, x2, y2, x, y);
    }
    fn close(&mut self) {
        self.path.close();
    }
}

/// 화면 작업 영역 안에 들어오도록 창의 왼쪽 위 좌표를 정합니다. 단위는 물리 픽셀입니다.
pub fn place(cursor: (i32, i32), work_area: (i32, i32, i32, i32), scale: f32) -> (i32, i32) {
    let (left, top, right, bottom) = work_area;
    let pixels = |value: f32| (value * scale).round() as i32;
    let fit = |position: i32, low: i32, high: i32| position.min(high).max(low);
    (
        fit(cursor.0 - pixels(CENTER), left, right - pixels(WIDTH)),
        fit(cursor.1 - pixels(CENTER), top, bottom - pixels(HEIGHT)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::available_operations;

    fn wheel() -> Wheel {
        let files = vec![PathBuf::from("a.png")];
        Wheel { operations: available_operations(&files, false), files, hover: None, entered: true }
    }

    #[test]
    fn hits_segments_but_not_center_gap_or_outside() {
        let mut wheel = wheel();
        assert_eq!(wheel.hit(CENTER, CENTER), None);
        assert_eq!(wheel.hit(0.0, 0.0), None);
        assert_eq!(wheel.hit(CENTER, 69.0), Some(0));
        let step = TAU / wheel.operations.len() as f32;
        let at = |angle: f32| (CENTER + 121.0 * angle.cos(), CENTER + 121.0 * angle.sin());
        let gap = at(-PI / 2.0 + step / 2.0);
        assert_eq!(wheel.hit(gap.0, gap.1), None);
        for index in 0..wheel.operations.len() {
            let point = at(-PI / 2.0 + index as f32 * step);
            assert_eq!(wheel.hit(point.0, point.1), Some(index));
        }
        assert!(wheel.point_at(CENTER, 69.0) && !wheel.point_at(CENTER, 70.0));
        assert_eq!(wheel.hovered().unwrap().id, "png");
    }

    #[test]
    fn renders_at_every_scale_and_highlights_the_hovered_segment() {
        let mut wheel = wheel();
        wheel.hover = Some(0);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let pixmap = wheel.render(scale);
            assert_eq!((pixmap.width(), pixmap.height()), ((WIDTH * scale) as u32, (HEIGHT * scale) as u32));
            let at = |x: f32, y: f32| pixmap.pixel((x * scale) as u32, (y * scale) as u32).unwrap();
            assert_eq!(at(1.0, 1.0).alpha(), 1);
            let highlight = at(CENTER, 24.0);
            assert_eq!((highlight.red(), highlight.green(), highlight.blue()), (0xFF, 0xAA, 0x5C));
        }
    }

    #[test]
    fn font_covers_every_label() {
        let text = "한글변환Citrus0123456789".to_owned();
        let labels = wheel().operations.iter().map(|item| format!("{}{}", item.label, item.description)).collect::<String>();
        for character in (text + &labels).chars() {
            assert!(
                REGULAR.0.glyph_index(character).is_some() && SEMIBOLD.0.glyph_index(character).is_some(),
                "{character}"
            );
        }
    }

    #[test]
    fn stays_inside_the_work_area() {
        assert_eq!(place((500, 500), (0, 0, 1920, 1040), 1.0), (310, 310));
        assert_eq!(place((0, 1039), (0, 0, 1920, 1040), 1.0), (0, 620));
        assert_eq!(place((-100, 5), (-1920, 0, 0, 1040), 1.5), (-570, 0));
    }

    #[test]
    fn colors_match_the_window_theme() {
        let theme = include_str!("../ui/theme.slint");
        for (name, color) in
            [("ground", GROUND), ("raised", RAISED), ("text", TEXT), ("citrus", CITRUS), ("on-citrus", ON_CITRUS)]
        {
            assert!(theme.contains(&format!("<color> {name}: #{color:06X};")), "{name}");
        }
    }
}
