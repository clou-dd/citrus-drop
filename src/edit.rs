//! 변환 전에 이미지에 적용하는 회전·뒤집기·자르기·크기 변경.
use image::{RgbaImage, imageops};

const FULL: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
pub const MAX_EDGE: u32 = 20_000;

/// 좌우 뒤집기, 회전, 자르기, 크기 변경 순서로 적용합니다.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    flip: bool,
    /// 시계 방향 90도 회전 횟수, 0~3.
    turns: u8,
    /// 회전한 이미지에서 남길 영역의 왼쪽·위·오른쪽·아래. 0~1 비율입니다.
    crop: [f32; 4],
    /// 긴 변의 최대 길이. 작은 이미지를 키우지는 않습니다.
    pub long_edge: Option<u32>,
}

impl Default for Edit {
    fn default() -> Self {
        Self { flip: false, turns: 0, crop: FULL, long_edge: None }
    }
}

impl Edit {
    pub fn rotate_right(&mut self) {
        self.turns = (self.turns + 1) % 4;
        let [left, top, right, bottom] = self.crop;
        self.crop = [1.0 - bottom, left, 1.0 - top, right];
    }

    pub fn rotate_left(&mut self) {
        for _ in 0..3 {
            self.rotate_right();
        }
    }

    pub fn flip_horizontal(&mut self) {
        // 이미 회전한 이미지를 뒤집으면 회전 방향이 반대가 됩니다.
        self.flip = !self.flip;
        self.turns = (4 - self.turns) % 4;
        let [left, top, right, bottom] = self.crop;
        self.crop = [1.0 - right, top, 1.0 - left, bottom];
    }

    pub fn flip_vertical(&mut self) {
        self.flip_horizontal();
        self.rotate_right();
        self.rotate_right();
    }

    pub fn crop(&self) -> [f32; 4] {
        self.crop
    }

    pub fn is_cropped(&self) -> bool {
        self.crop != FULL
    }

    pub fn set_crop(&mut self, crop: [f32; 4]) {
        let [left, top, right, bottom] = crop.map(|value| value.clamp(0.0, 1.0));
        self.crop = if left < right && top < bottom { [left, top, right, bottom] } else { FULL };
    }

    /// 가운데를 기준으로 비율에 맞는 가장 큰 영역을 고릅니다. 세로 이미지에서는 비율도 세로로 바꿉니다.
    pub fn crop_to_aspect(&mut self, original: (u32, u32), aspect: Option<f32>) {
        let (width, height) = self.rotated(original);
        self.crop = aspect.map_or(FULL, |aspect| {
            let aspect = if height > width { 1.0 / aspect } else { aspect };
            let ratio = aspect * height as f32 / width as f32;
            let (wide, high) = (ratio.min(1.0), (1.0 / ratio).min(1.0));
            [(1.0 - wide) / 2.0, (1.0 - high) / 2.0, (1.0 + wide) / 2.0, (1.0 + high) / 2.0]
        });
    }

    pub fn rotated(&self, (width, height): (u32, u32)) -> (u32, u32) {
        if self.turns % 2 == 1 { (height, width) } else { (width, height) }
    }

    /// 자를 영역의 왼쪽·위·너비·높이. 적어도 1픽셀은 남깁니다.
    fn crop_pixels(&self, original: (u32, u32)) -> [u32; 4] {
        let (width, height) = self.rotated(original);
        let span = |from: f32, to: f32, length: u32| {
            let at = |value: f32| (f64::from(value) * f64::from(length)).round() as u32;
            // 너비를 먼저 반올림해 1:1 비율이 항상 정사각형이 되게 합니다.
            let size = at(to - from).clamp(1, length.max(1));
            (at(from).min(length.saturating_sub(size)), size)
        };
        let [left, top, right, bottom] = self.crop;
        let ((x, wide), (y, high)) = (span(left, right, width), span(top, bottom, height));
        [x, y, wide, high]
    }

    /// 원본 크기에 적용했을 때의 결과 크기.
    pub fn size(&self, original: (u32, u32)) -> (u32, u32) {
        let [_, _, width, height] = self.crop_pixels(original);
        let long = width.max(height);
        match self.long_edge {
            Some(edge) if edge < long => {
                let scale = f64::from(edge) / f64::from(long);
                let scaled = |value: u32| ((f64::from(value) * scale).round() as u32).max(1);
                (scaled(width), scaled(height))
            }
            _ => (width, height),
        }
    }

    /// 자르기 전 방향만 맞춘 이미지. 편집 화면의 미리보기에 사용합니다.
    pub fn oriented(&self, mut image: RgbaImage) -> RgbaImage {
        if self.flip {
            imageops::flip_horizontal_in_place(&mut image);
        }
        match self.turns {
            1 => imageops::rotate90(&image),
            2 => {
                imageops::rotate180_in_place(&mut image);
                image
            }
            3 => imageops::rotate270(&image),
            _ => image,
        }
    }

    pub fn apply(&self, image: RgbaImage) -> RgbaImage {
        let original = image.dimensions();
        let (width, height) = self.size(original);
        let [x, y, wide, high] = self.crop_pixels(original);
        let mut image = self.oriented(image);
        if (wide, high) != image.dimensions() {
            image = imageops::crop_imm(&image, x, y, wide, high).to_image();
        }
        if (width, height) == image.dimensions() { image } else { resize(image, width, height) }
    }

    /// 파일 목록에 표시할 요약. 바꾼 것이 없으면 비어 있습니다.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.turns != 0 {
            parts.push("회전".to_owned());
        }
        if self.flip {
            parts.push("뒤집기".to_owned());
        }
        if self.is_cropped() {
            parts.push("자르기".to_owned());
        }
        if let Some(edge) = self.long_edge {
            parts.push(format!("{edge}px"));
        }
        parts.join(", ")
    }
}

/// 투명한 픽셀의 색이 가장자리로 번지지 않도록 불투명도를 곱한 상태에서 줄입니다.
fn resize(mut image: RgbaImage, width: u32, height: u32) -> RgbaImage {
    let transparent = image.pixels().any(|pixel| pixel[3] < 255);
    if transparent {
        for pixel in image.pixels_mut() {
            let alpha = u32::from(pixel[3]);
            for channel in 0..3 {
                pixel[channel] = ((u32::from(pixel[channel]) * alpha + 127) / 255) as u8;
            }
        }
    }
    let mut result = imageops::resize(&image, width, height, imageops::FilterType::Lanczos3);
    if transparent {
        for pixel in result.pixels_mut() {
            let alpha = u32::from(pixel[3]);
            for channel in 0..3 {
                pixel[channel] =
                    (u32::from(pixel[channel]) * 255 + alpha / 2).checked_div(alpha).unwrap_or(0).min(255) as u8;
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    /// 픽셀마다 값이 다른 3×2 이미지.
    fn sample() -> RgbaImage {
        RgbaImage::from_fn(3, 2, |x, y| Rgba([(x + y * 3) as u8, 0, 0, 255]))
    }

    fn values(image: &RgbaImage) -> (u32, Vec<u8>) {
        (image.width(), image.pixels().map(|pixel| pixel[0]).collect())
    }

    #[test]
    fn steps_match_editing_the_picture_directly() {
        type Step = (fn(&mut Edit), fn(&RgbaImage) -> RgbaImage);
        let steps: [Step; 4] = [
            (Edit::rotate_right, |image| imageops::rotate90(image)),
            (Edit::rotate_left, |image| imageops::rotate270(image)),
            (Edit::flip_horizontal, |image| imageops::flip_horizontal(image)),
            (Edit::flip_vertical, |image| imageops::flip_vertical(image)),
        ];
        // 어떤 순서로 세 번 눌러도 눈에 보이는 그대로, 자른 영역도 같은 부분을 유지합니다.
        for index in 0..64 {
            let mut edit = Edit::default();
            edit.set_crop([1.0 / 3.0, 0.0, 1.0, 0.5]);
            let (mut whole, mut cropped) = (sample(), imageops::crop_imm(&sample(), 1, 0, 2, 1).to_image());
            for step in [index % 4, index / 4 % 4, index / 16] {
                steps[step].0(&mut edit);
                (whole, cropped) = (steps[step].1(&whole), steps[step].1(&cropped));
            }
            assert_eq!(values(&edit.oriented(sample())), values(&whole), "{index}");
            assert_eq!(values(&edit.apply(sample())), values(&cropped), "{index}");
            assert_eq!(edit.size((3, 2)), cropped.dimensions());
        }
    }

    #[test]
    fn aspect_follows_the_orientation() {
        let mut edit = Edit::default();
        edit.crop_to_aspect((1600, 1000), Some(4.0 / 3.0));
        assert_eq!(edit.size((1600, 1000)), (1333, 1000));
        edit.crop_to_aspect((1000, 1600), Some(16.0 / 9.0));
        assert_eq!(edit.size((1000, 1600)), (900, 1600));
        edit.crop_to_aspect((1000, 1600), None);
        assert_eq!(edit, Edit::default());
    }

    #[test]
    fn resizing_only_shrinks_and_keeps_edges_clean() {
        let mut edit = Edit { long_edge: Some(50), ..Edit::default() };
        assert_eq!(edit.size((200, 100)), (50, 25));
        assert_eq!(edit.size((40, 20)), (40, 20));
        assert_eq!(edit.size((20_000, 1)), (50, 1));
        let image = RgbaImage::from_fn(200, 100, |x, _| if x < 99 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 255, 0, 0]) });
        let result = edit.apply(image);
        assert!(result.pixels().filter(|pixel| pixel[3] > 8).all(|pixel| pixel[1] < 40), "투명한 색이 번졌습니다");
        edit.set_crop([0.5, 0.5, 0.5, 0.5]);
        assert!(!edit.is_cropped());
        edit.set_crop([0.999, 0.999, 1.0, 1.0]);
        assert_eq!(edit.apply(sample()).dimensions(), (1, 1));
        assert_eq!(edit.summary(), "자르기, 50px");
    }
}
