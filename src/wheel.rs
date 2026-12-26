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

/// 가운데 단추의 반지름입니다.
const CORE: f32 = 62.0;
/// 껍질 선의 중심 반지름과 두께입니다.
const PEEL_RADIUS: f32 = OUTER + 9.0;
const PEEL_WIDTH: f32 = 8.0;

// 앞의 세 값은 ui/theme.slint와 같아야 합니다. 아래 테스트에서 일치 여부를 확인합니다.
const INK: u32 = 0x14213A;
const PITH: u32 = 0xFFF3E2;
const PEEL: u32 = 0xF28A1E;
const PEEL_REST: u32 = 0xFFD3A1;
const FLESH: u32 = 0xFFB45F;
const FLESH_HOVER: u32 = 0xFFCB8F;
const FLESH_REST: u32 = 0xFFDDB5;

/// 감귤 단면의 상태. 끌 때 뜨는 메뉴와 기본 창이 같은 그림을 사용합니다.
#[derive(Default)]
pub struct Slice<'a> {
    pub labels: Vec<&'a str>,
    pub selected: Option<usize>,
    pub hover: Option<usize>,
    /// 파일을 창 위로 끌고 있으면 전체를 밝힙니다.
    pub inviting: bool,
    /// 작업 중이면 끝난 비율입니다. 껍질이 위에서부터 시계 방향으로 찹니다.
    pub progress: Option<f32>,
}

/// 목록이 비었을 때 보여줄 조각 수.
const EMPTY_SEGMENTS: usize = 9;

/// 논리 좌표가 가리키는 조각입니다. 중앙·조각 사이의 틈은 실행 영역이 아닙니다.
pub fn hit(count: usize, x: f32, y: f32) -> Option<usize> {
    let (x, y) = (x - CENTER, y - CENTER);
    if count == 0 || !(INNER..=OUTER).contains(&x.hypot(y)) {
        return None;
    }
    let step = TAU / count as f32;
    let angle = (y.atan2(x) + PI / 2.0 + step / 2.0).rem_euclid(TAU);
    let index = ((angle / step) as usize).min(count - 1);
    let within = angle - index as f32 * step;
    (GAP..=step - GAP).contains(&within).then_some(index)
}

impl Slice<'_> {
    /// 가로·세로가 `side` 픽셀인 그림. 가운데 단추는 화면 쪽에서 그립니다.
    pub fn render(&self, side: u32) -> Pixmap {
        let side = side.max(1);
        let scale = side as f32 / (CENTER * 2.0);
        let mut canvas = Canvas {
            pixmap: Pixmap::new(side, side).expect("그림 크기는 0보다 큽니다"),
            transform: Transform::from_scale(scale, scale),
        };
        self.draw(&mut canvas);
        canvas.pixmap
    }

    fn draw(&self, canvas: &mut Canvas) {
        let pith = PathBuilder::from_circle(CENTER, CENTER, PEEL_RADIUS).expect("원");
        canvas.fill(&pith, PITH);
        canvas.stroke(&pith, if self.progress.is_some() { PEEL_REST } else { PEEL }, PEEL_WIDTH);
        if let Some(arc) = self.progress.and_then(peel) {
            canvas.stroke(&arc, PEEL, PEEL_WIDTH);
        }
        let count = if self.labels.is_empty() { EMPTY_SEGMENTS } else { self.labels.len() };
        let step = TAU / count as f32;
        for index in 0..count {
            let angle = index as f32 * step - PI / 2.0;
            let selected = self.selected == Some(index);
            let color = match () {
                () if selected => INK,
                () if self.progress.is_some() => FLESH_REST,
                () if self.inviting || self.hover == Some(index) => FLESH_HOVER,
                () => FLESH,
            };
            let segment = segment(angle, step);
            canvas.fill(&segment, color);
            canvas.stroke(&segment, color, CORNER * 2.0);
            if let Some(label) = self.labels.get(index) {
                let (x, y) = (CENTER + LABEL_RADIUS * angle.cos(), CENTER + LABEL_RADIUS * angle.sin());
                canvas.text(label, x, y, 15.0, if selected { PITH } else { INK }, true, 84.0);
            }
        }
    }
}

/// 위쪽에서 시작해 끝난 비율만큼 도는 껍질 경로입니다.
fn peel(progress: f32) -> Option<Path> {
    let points = (progress.clamp(0.0, 1.0) * 180.0).round() as usize;
    let mut path = PathBuilder::new();
    for point in 0..=points {
        let angle = TAU * point as f32 / 180.0 - PI / 2.0;
        let (x, y) = (CENTER + PEEL_RADIUS * angle.cos(), CENTER + PEEL_RADIUS * angle.sin());
        if path.is_empty() { path.move_to(x, y) } else { path.line_to(x, y) }
    }
    if points == 0 { None } else { path.finish() }
}

#[derive(Default)]
pub struct Wheel {
    pub files: Vec<PathBuf>,
    pub operations: Vec<Operation>,
    pub hover: Option<usize>,
    /// 파일이 메뉴 위에 들어온 적이 있는지 나타냅니다.
    pub entered: bool,
}

impl Wheel {
    /// 강조 항목이 바뀌어 다시 그려야 하면 true를 반환합니다.
    pub fn point_at(&mut self, x: f32, y: f32) -> bool {
        let hover = hit(self.operations.len(), x, y);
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
        let labels = self.operations.iter().map(|operation| operation.label).collect();
        Slice { labels, selected: self.hover, ..Slice::default() }.draw(&mut canvas);
        canvas.fill(&PathBuilder::from_circle(CENTER, CENTER, CORE).expect("원"), INK);
        if let Some(operation) = self.hovered() {
            canvas.text(operation.label, CENTER, CENTER - 18.0, 16.0, PITH, true, 108.0);
            canvas.text(operation.description, CENTER, CENTER + 14.0, 12.0, PITH, false, 100.0);
        } else if !self.files.is_empty() {
            canvas.text(&format!("파일 {}개", self.files.len()), CENTER, CENTER, 16.0, PITH, true, 108.0);
        } else {
            canvas.text("여기로 끌어오세요", CENTER, CENTER, 14.0, PITH, true, 80.0);
        }
        // 양 끝이 둥근 선으로 안내 문구의 알약 모양 바탕을 그립니다.
        let mut pill = PathBuilder::new();
        pill.move_to(66.0, 400.0);
        pill.line_to(314.0, 400.0);
        canvas.stroke(&pill.finish().expect("선"), INK, 32.0);
        canvas.text(self.hint(), CENTER, 400.0, 12.0, PITH, false, 264.0);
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

    fn at_point(wheel: &Wheel, x: f32, y: f32) -> Option<usize> {
        hit(wheel.operations.len(), x, y)
    }

    #[test]
    fn hits_segments_but_not_center_gap_or_outside() {
        let mut wheel = wheel();
        assert_eq!(at_point(&wheel, CENTER, CENTER), None);
        assert_eq!(at_point(&wheel, 0.0, 0.0), None);
        assert_eq!(at_point(&wheel, CENTER, 69.0), Some(0));
        let step = TAU / wheel.operations.len() as f32;
        let at = |angle: f32| (CENTER + 121.0 * angle.cos(), CENTER + 121.0 * angle.sin());
        let gap = at(-PI / 2.0 + step / 2.0);
        assert_eq!(at_point(&wheel, gap.0, gap.1), None);
        for index in 0..wheel.operations.len() {
            let point = at(-PI / 2.0 + index as f32 * step);
            assert_eq!(at_point(&wheel, point.0, point.1), Some(index));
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
            assert_eq!((highlight.red(), highlight.green(), highlight.blue()), (0x14, 0x21, 0x3A));
        }
    }

    #[test]
    fn peel_fills_clockwise_with_the_progress() {
        let slice = Slice { progress: Some(0.5), ..Slice::default() }.render(380);
        let red_green_blue = |x: f32, y: f32| {
            let pixel = slice.pixel(x as u32, y as u32).unwrap();
            u32::from_be_bytes([0, pixel.red(), pixel.green(), pixel.blue()])
        };
        assert_eq!(red_green_blue(CENTER + PEEL_RADIUS, CENTER), PEEL);
        assert_eq!(red_green_blue(CENTER - PEEL_RADIUS, CENTER), PEEL_REST);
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
        for (name, color) in [("ink", INK), ("pith", PITH), ("peel", PEEL)] {
            assert!(theme.contains(&format!("<color> {name}: #{color:06X};")), "{name}");
        }
    }
}
