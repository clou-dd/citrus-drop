//! 이미지·FFmpeg·ZIP 처리.
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use image::codecs::{gif::GifEncoder, jpeg::JpegEncoder};
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, RgbImage, RgbaImage};

use crate::error::{Error, Result, check_cancel};
use crate::options::Options;
use crate::storage::{publish_file, stem, temporary_output};

pub const MAX_PIXELS: u64 = 100_000_000;

pub fn timestamp() -> String {
    chrono::Local::now().format("%Y%m%d_%H%M%S").to_string()
}

fn unreadable(_: image::ImageError) -> Error {
    Error::new("이미지를 읽을 수 없습니다. 파일이 손상되었거나 확장자와 실제 형식이 다른지 확인해 주세요.")
}

/// 첫 프레임을 EXIF 방향이 반영된 8비트 RGBA로 읽습니다. 메타데이터는 가져오지 않습니다.
pub fn load_image(path: &Path) -> Result<RgbaImage> {
    let mut reader = ImageReader::new(BufReader::new(File::open(path)?)).with_guessed_format()?;
    reader.no_limits();
    let mut decoder = reader.into_decoder().map_err(unreadable)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(Error::new("1억 픽셀을 넘는 이미지는 처리하지 않습니다."));
    }
    // 허용한 크기의 16비트 RGBA까지만 메모리를 쓰게 합니다.
    let mut limits = Limits::no_limits();
    limits.max_alloc = Some(MAX_PIXELS * 8 + (64 << 20));
    decoder.set_limits(limits).map_err(unreadable)?;
    let orientation = decoder.orientation().map_err(unreadable)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(unreadable)?;
    image.apply_orientation(orientation);
    Ok(image.into_rgba8())
}

/// 편집한 내용이 있으면 적용해서 읽습니다.
pub fn load_edited(path: &Path, options: &Options) -> Result<RgbaImage> {
    let image = load_image(path)?;
    Ok(match options.edits.get(path) {
        Some(edit) => edit.apply(image),
        None => image,
    })
}

pub fn on_white(image: &RgbaImage) -> RgbImage {
    let mut result = RgbImage::new(image.width(), image.height());
    for (target, source) in result.pixels_mut().zip(image.pixels()) {
        let alpha = u32::from(source[3]);
        target.0 = [0, 1, 2].map(|channel| ((u32::from(source[channel]) * alpha + 255 * (255 - alpha) + 127) / 255) as u8);
    }
    result
}

pub fn write_jpeg(image: &RgbImage, output: impl Write, quality: u8, dpi: Option<u16>) -> image::ImageResult<()> {
    let mut encoder = JpegEncoder::new_with_quality(output, quality);
    if let Some(dpi) = dpi {
        encoder.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(dpi));
    }
    encoder.encode_image(image)
}

fn write_tiff(image: &RgbaImage, output: impl Write + Seek) -> std::result::Result<(), tiff::TiffError> {
    use tiff::encoder::{Compression, TiffEncoder, colortype::RGBA8, compression::DeflateLevel};
    TiffEncoder::new(output)?.with_compression(Compression::Deflate(DeflateLevel::Balanced)).write_image::<RGBA8>(
        image.width(),
        image.height(),
        image,
    )
}

fn encode_image(image: &RgbaImage, target: &str, quality: u8, output: File) -> Result<()> {
    let failed = |detail: String| {
        Error::new(format!("이 크기나 내용은 {} 형식으로 저장할 수 없습니다. ({detail})", target.to_uppercase()))
    };
    let mut writer = BufWriter::new(output);
    match target {
        "png" => image.write_to(&mut writer, image::ImageFormat::Png).map_err(|error| failed(error.to_string()))?,
        "bmp" => {
            on_white(image).write_to(&mut writer, image::ImageFormat::Bmp).map_err(|error| failed(error.to_string()))?
        }
        "jpg" => write_jpeg(&on_white(image), &mut writer, quality, None).map_err(|error| failed(error.to_string()))?,
        "gif" => GifEncoder::new_with_speed(&mut writer, 10)
            .encode(image, image.width(), image.height(), image::ExtendedColorType::Rgba8)
            .map_err(|error| failed(error.to_string()))?,
        "tiff" => write_tiff(image, &mut writer).map_err(|error| failed(error.to_string()))?,
        "webp" => {
            let encoder = webp_lossy::Encoder::new(webp_lossy::Config::new(f32::from(quality)));
            let content =
                encoder.encode_rgba(image.width(), image.height(), image).map_err(|error| failed(error.to_string()))?;
            writer.write_all(&content)?;
        }
        _ => return Err(Error::new("지원하지 않는 이미지 출력 형식입니다.")),
    }
    writer.flush()?;
    Ok(())
}

pub fn convert_image(input: &Path, target: &str, options: &Options, cancel: &AtomicBool) -> Result<PathBuf> {
    check_cancel(cancel)?;
    let folder = options.output_folder(input)?;
    let temporary = temporary_output(folder)?;
    let output = temporary.path().join(format!("output.{target}"));
    let image = load_edited(input, options)?;
    check_cancel(cancel)?;
    encode_image(&image, target, options.quality, File::create(&output)?)?;
    check_cancel(cancel)?;
    publish_file(&output, folder, &(stem(input) + "_converted"), target)
}

fn media_arguments(target: &str) -> Option<&'static [&'static str]> {
    Some(match target {
        "mp4" => &[
            "-map",
            "0:v:0",
            "-map",
            "0:a:0?",
            "-vf",
            "scale=trunc(iw/2)*2:trunc(ih/2)*2",
            "-c:v",
            "libx264",
            "-crf",
            "22",
            "-preset",
            "medium",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-movflags",
            "+faststart",
        ],
        "webm" => &["-map", "0:v:0", "-map", "0:a:0?", "-c:v", "libvpx-vp9", "-crf", "32", "-b:v", "0", "-c:a", "libopus"],
        "mp3" => &["-vn", "-map", "0:a:0", "-c:a", "libmp3lame", "-q:a", "2"],
        "wav" => &["-vn", "-map", "0:a:0", "-c:a", "pcm_s16le"],
        "flac" => &["-vn", "-map", "0:a:0", "-c:a", "flac"],
        "ogg" => &["-vn", "-map", "0:a:0", "-c:a", "libvorbis", "-q:a", "5"],
        _ => return None,
    })
}

/// 셸을 거치지 않습니다. 오류 출력은 파일로 받아 파이프 교착을 방지합니다.
pub fn run_process(program: &Path, arguments: &[OsString], log: &Path, cancel: &AtomicBool) -> Result<()> {
    check_cancel(cancel)?;
    let mut command = Command::new(program);
    command.args(arguments).stdin(Stdio::null()).stdout(Stdio::null()).stderr(File::create(log)?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn()?;
    let status = loop {
        let step = check_cancel(cancel).and_then(|()| Ok(child.try_wait()?));
        match step {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        }
    };
    if status.success() {
        return Ok(());
    }
    let mut stream = File::open(log)?;
    let length = stream.metadata()?.len();
    stream.seek(SeekFrom::Start(length.saturating_sub(12_000)))?;
    let mut detail = Vec::new();
    stream.read_to_end(&mut detail)?;
    let code = status.code().map_or_else(|| "중단됨".to_owned(), |code| code.to_string());
    Err(Error::new(format!("FFmpeg 변환 실패 ({code}): {}", String::from_utf8_lossy(&detail).trim())))
}

pub fn convert_media(
    input: &Path,
    target: &str,
    ffmpeg: Option<&Path>,
    options: &Options,
    cancel: &AtomicBool,
) -> Result<PathBuf> {
    let ffmpeg = ffmpeg.filter(|path| path.is_file()).ok_or_else(|| Error::new("FFmpeg 실행 파일을 먼저 선택해 주세요."))?;
    let codec = media_arguments(target).ok_or_else(|| Error::new("지원하지 않는 영상·음성 형식입니다."))?;
    check_cancel(cancel)?;
    let folder = options.output_folder(input)?;
    let temporary = temporary_output(folder)?;
    let output = temporary.path().join(format!("output.{target}"));
    let mut arguments: Vec<OsString> =
        ["-nostdin", "-hide_banner", "-loglevel", "error", "-n", "-i"].iter().map(OsString::from).collect();
    arguments.push(input.into());
    arguments.extend(codec.iter().map(OsString::from));
    arguments.push(output.clone().into());
    run_process(ffmpeg, &arguments, &temporary.path().join("errors.log"), cancel)?;
    if fs::metadata(&output).map_or(0, |data| data.len()) == 0 {
        return Err(Error::new("변환 결과 파일이 비어 있습니다."));
    }
    check_cancel(cancel)?;
    publish_file(&output, folder, &(stem(input) + "_converted"), target)
}

pub fn create_archive(files: &[PathBuf], options: &Options, cancel: &AtomicBool) -> Result<PathBuf> {
    use chrono::{Datelike, Timelike};
    let first = files.first().ok_or_else(|| Error::new("압축할 파일이 없습니다."))?;
    check_cancel(cancel)?;
    let folder = options.output_folder(first)?;
    let temporary = temporary_output(folder)?;
    let output = temporary.path().join("output.zip");
    let zip_error = |error: zip::result::ZipError| Error::new(error.to_string());
    let mut archive = zip::ZipWriter::new(BufWriter::new(File::create(&output)?));
    let mut names = HashSet::new();
    let mut buffer = vec![0; 1 << 16];
    for path in files {
        check_cancel(cancel)?;
        let original = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let (base, extension) = (stem(path), path.extension().map(|value| format!(".{}", value.to_string_lossy())));
        let name = std::iter::once(original)
            .chain((2..).map(|index| format!("{base}_{index}{}", extension.as_deref().unwrap_or_default())))
            .find(|name| names.insert(name.to_lowercase()))
            .expect("이름 후보는 끝나지 않습니다");
        let mut source = File::open(path)?;
        let modified = source.metadata()?.modified().ok().map(chrono::DateTime::<chrono::Local>::from).and_then(|time| {
            let year = u16::try_from(time.year()).ok()?;
            let [month, day, hour, minute, second] =
                [time.month(), time.day(), time.hour(), time.minute(), time.second()].map(|value| value as u8);
            zip::DateTime::from_date_and_time(year, month, day, hour, minute, second).ok()
        });
        let entry = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .last_modified_time(modified.unwrap_or_default())
            .large_file(true);
        archive.start_file(name, entry).map_err(zip_error)?;
        loop {
            check_cancel(cancel)?;
            let count = source.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            archive.write_all(&buffer[..count])?;
        }
    }
    archive.finish().map_err(zip_error)?.flush()?;
    check_cancel(cancel)?;
    publish_file(&output, folder, &format!("Citrus_{}", timestamp()), "zip")
}
