//! 캡처와 안내 영상이 함께 쓰는 예시 이미지.
/// 바다 위로 해가 지는 예시 이미지. 번호에 따라 해가 낮아지고 하늘이 어두워집니다.
pub fn landscape(index: u8) -> image::RgbImage {
    let late = f32::from(index);
    const SIZE: (u32, u32) = (1600, 1000);
    let mix = |from: [f32; 3], to: [f32; 3], amount: f32| {
        [0, 1, 2].map(|channel| from[channel] + (to[channel] - from[channel]) * amount.clamp(0.0, 1.0))
    };
    image::RgbImage::from_fn(SIZE.0, SIZE.1, |x, y| {
        let (x, y) = (x as f32, y as f32);
        let sun = 150.0 - (x - 1040.0 + late * 260.0).hypot(y - 520.0 - late * 60.0);
        let color = if y < 640.0 {
            let sky = mix(
                [52.0 - late * 14.0, 78.0 - late * 20.0, 140.0 - late * 24.0],
                [255.0 - late * 18.0, 178.0 - late * 34.0, 120.0],
                y / 640.0,
            );
            mix(sky, [255.0, 236.0, 190.0], sun + 0.5)
        } else {
            let sea = mix([190.0, 120.0, 110.0], [24.0, 48.0, 92.0], (y - 640.0) / 300.0);
            let glitter = 1.0 - (x - 1040.0 + late * 260.0).abs() / (110.0 + (y * 0.21).sin() * 60.0);
            mix(sea, [255.0, 214.0, 160.0], glitter * 0.7)
        };
        let shore = 860.0 + (x / 260.0).sin() * 34.0 - x * 0.05;
        image::Rgb(mix(color, [15.0, 26.0, 48.0], y - shore).map(|value| value as u8))
    })
}
