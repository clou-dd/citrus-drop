//! 이미지·PDF·ZIP·FFmpeg 변환 검사. 모든 파일은 임시 폴더에만 만듭니다.
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use citrus_drop::convert::{convert_image, convert_media, create_archive, load_image, run_process};
use citrus_drop::edit::Edit;
use citrus_drop::error::Error;
use citrus_drop::jobs::{BatchResult, Event, run_batch};
use citrus_drop::models::{available_operations, normalize_files};
use citrus_drop::options::Options;
use citrus_drop::pdf::{convert_pdf, images_to_pdf, merge_pdfs, split_pdf};
use image::{Rgba, RgbaImage};
use tempfile::TempDir;

static RUN: AtomicBool = AtomicBool::new(false);

fn options() -> Options {
    Options::default()
}

fn quiet(_: usize, _: usize) {}

fn folder() -> TempDir {
    tempfile::tempdir().unwrap()
}

/// 왼쪽 위 16px이 투명한 이미지.
fn sample(folder: &Path) -> PathBuf {
    let path = folder.join("한글 공백 & $ 이미지.png");
    RgbaImage::from_fn(80, 40, |x, y| if x < 16 && y < 16 { Rgba([0; 4]) } else { Rgba([240, 60, 20, 255]) })
        .save(&path)
        .unwrap();
    path
}

fn fixture(folder: &Path, name: &str) -> PathBuf {
    let path = folder.join(name);
    fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name), &path).unwrap();
    path
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> =
        fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

fn ids(files: &[PathBuf], ffmpeg: bool) -> Vec<&'static str> {
    available_operations(files, ffmpeg).iter().map(|item| item.id).collect()
}

#[test]
fn every_image_format_keeps_the_original_and_size() {
    let folder = folder();
    let source = sample(folder.path());
    let original = fs::read(&source).unwrap();
    for target in ["png", "jpg", "bmp", "tiff", "gif", "webp"] {
        let output = convert_image(&source, target, &options(), &RUN).unwrap();
        assert_eq!(output.file_name().unwrap().to_str().unwrap(), format!("한글 공백 & $ 이미지_converted.{target}"));
        let image = load_image(&output).unwrap();
        assert_eq!(image.dimensions(), (80, 40), "{target}");
        let (corner, body) = (image.get_pixel(1, 1), image.get_pixel(60, 30));
        if matches!(target, "jpg" | "bmp") {
            assert!(corner.0.iter().all(|value| *value > 210), "{target}: {corner:?}");
        } else {
            assert_eq!(corner[3], 0, "{target}");
        }
        assert!(body[0] > 215 && body[1].abs_diff(60) < 20 && body[2] < 50, "{target}: {body:?}");
    }
    assert_eq!(fs::read(&source).unwrap(), original);
}

#[test]
fn existing_results_are_numbered_not_replaced() {
    let folder = folder();
    let source = sample(folder.path());
    let first = convert_image(&source, "png", &options(), &RUN).unwrap();
    fs::write(&first, "keep").unwrap();
    let second = convert_image(&source, "png", &options(), &RUN).unwrap();
    assert!(second.to_string_lossy().ends_with("_converted_2.png"));
    assert_eq!(fs::read(&first).unwrap(), b"keep");
}

#[test]
fn orientation_is_applied_and_metadata_is_dropped() {
    let folder = folder();
    let output = convert_image(&fixture(folder.path(), "oriented.jpg"), "jpg", &options(), &RUN).unwrap();
    assert_eq!(load_image(&output).unwrap().dimensions(), (3, 2));
    let content = fs::read(&output).unwrap();
    assert!(!content.windows(14).any(|part| part == b"private author"));
}

#[test]
fn animated_and_multipage_images_use_the_first_frame() {
    let folder = folder();
    for name in ["animated.gif", "animated.webp", "pages.tif"] {
        let image = load_image(&fixture(folder.path(), name)).unwrap();
        assert_eq!((image.dimensions(), image.get_pixel(15, 10).0), ((30, 20), [255, 0, 0, 255]), "{name}");
    }
}

#[test]
fn deep_grayscale_and_cmyk_keep_their_colors() {
    let folder = folder();
    for name in ["gray16.png", "gray16be.tif"] {
        let image = load_image(&fixture(folder.path(), name)).unwrap();
        assert_eq!(image.pixels().map(|pixel| pixel[0]).collect::<Vec<_>>(), [0, 64, 128, 255], "{name}");
    }
    let red = load_image(&fixture(folder.path(), "cmyk.jpg")).unwrap().get_pixel(4, 4).0;
    assert!(red[0] > 200 && red[1] < 60 && red[2] < 60, "{red:?}");
}

#[test]
fn unreadable_image_explains_itself_and_leaves_nothing() {
    let folder = folder();
    let source = folder.path().join("broken.png");
    fs::write(&source, "not an image").unwrap();
    let error = convert_image(&source, "jpg", &options(), &RUN).unwrap_err().to_string();
    assert!(error.contains("이미지를 읽을 수 없습니다"), "{error}");
    assert_eq!(names(folder.path()), ["broken.png"]);
}

#[test]
fn archive_renames_duplicates_and_keeps_content() {
    let folder = folder();
    let files: Vec<PathBuf> = ["a", "b"]
        .iter()
        .map(|name| {
            let path = folder.path().join(name).join(if *name == "a" { "same.txt" } else { "Same.txt" });
            fs::create_dir(path.parent().unwrap()).unwrap();
            fs::write(&path, name).unwrap();
            path
        })
        .collect();
    let output = create_archive(&files, &options(), &RUN).unwrap();
    let mut archive = zip::ZipArchive::new(fs::File::open(output).unwrap()).unwrap();
    let contents: Vec<_> = (0..archive.len())
        .map(|index| {
            let mut file = archive.by_index(index).unwrap();
            assert!(file.last_modified().unwrap().year() >= 2026);
            (file.name().unwrap().to_string(), std::io::read_to_string(&mut file).unwrap())
        })
        .collect();
    assert_eq!(contents, [("same.txt".into(), "a".into()), ("Same_2.txt".into(), "b".into())]);
}

#[test]
fn batch_continues_after_a_failure_and_stops_when_cancelled() {
    let folder = folder();
    let source = sample(folder.path());
    let broken = folder.path().join("broken.png");
    fs::write(&broken, "not an image").unwrap();
    let entries = RefCell::new(Vec::new());
    let result = run_batch(&[broken, source.clone()], "png", &options(), None, &RUN, &|event| {
        if let Event::Entry { failed, .. } = event {
            entries.borrow_mut().push(failed);
        }
    });
    assert_eq!(result, BatchResult { succeeded: 1, failed: 1, cancelled: false });
    assert_eq!(*entries.borrow(), [true, false]);

    let cancel = AtomicBool::new(false);
    let other = folder.path().join("other.png");
    fs::copy(&source, &other).unwrap();
    let result = run_batch(&[source, other], "bmp", &options(), None, &cancel, &|event| {
        if matches!(event, Event::Entry { .. }) {
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert_eq!(result, BatchResult { succeeded: 1, failed: 0, cancelled: true });
    assert!(names(folder.path()).iter().all(|name| !name.starts_with(".citrus-drop-")));
}

#[test]
fn unsupported_combination_is_rejected() {
    let folder = folder();
    let source = sample(folder.path());
    for operation in ["pdf_png", "mp4", "path", "unknown"] {
        assert_eq!(run_batch(std::slice::from_ref(&source), operation, &options(), None, &RUN, &|_| {}).failed, 1);
    }
}

#[test]
fn menu_follows_the_file_kinds() {
    let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
    assert_eq!(ids(&paths(&["a.png", "a.txt"]), true), ["zip", "path"]);
    assert_eq!(ids(&paths(&["a.PDF"]), false)[..3], ["pdf_png", "pdf_jpg", "pdf_txt"]);
    assert_eq!(ids(&paths(&["a.mp4"]), false), ["zip", "path"]);
    assert_eq!(ids(&paths(&["a.mp4"]), true), ["mp4", "webm", "mp3", "wav", "flac", "ogg", "zip", "path"]);
    assert_eq!(ids(&paths(&["a.wav"]), true)[0], "mp3");
    assert!(ids(&paths(&["a.JPEG", "b.webp"]), false).contains(&"pdf"));
    assert!(ids(&[], true).is_empty());

    let folder = folder();
    let source = sample(folder.path());
    let given = [source.clone(), source.clone(), folder.path().into(), folder.path().join("missing")];
    assert_eq!(normalize_files(given), [source]);
}

#[test]
fn image_pdf_keeps_order_orientation_and_color() {
    let folder = folder();
    let landscape = sample(folder.path());
    let portrait = folder.path().join("portrait.png");
    RgbaImage::from_pixel(40, 80, Rgba([0, 0, 255, 255])).save(&portrait).unwrap();
    let document = images_to_pdf(&[landscape, portrait], &options(), &RUN, &quiet).unwrap();
    let pages = convert_pdf(&document, "pdf_png", &options(), &RUN, &quiet).unwrap();
    assert_eq!(names(&pages), ["page-1.png", "page-2.png"]);
    let first = load_image(&pages.join("page-1.png")).unwrap();
    let second = load_image(&pages.join("page-2.png")).unwrap();
    assert_eq!(first.dimensions(), (1754, 1241));
    assert_eq!(second.dimensions(), (1241, 1754));
    assert_eq!(first.get_pixel(877, 620).0, [240, 60, 20, 255]);
    assert_eq!(second.get_pixel(620, 877).0, [0, 0, 255, 255]);
    assert_eq!(second.get_pixel(5, 5).0, [255; 4]);
    // 150 DPI = 5906 픽셀/미터
    let content = fs::read(pages.join("page-1.png")).unwrap();
    let density = content.windows(4).position(|part| part == b"pHYs").unwrap();
    assert_eq!(content[density + 4..density + 8], 5906u32.to_be_bytes());
}

#[test]
fn pdf_pages_become_jpg_in_a_new_folder_each_time() {
    let folder = folder();
    let source = fixture(folder.path(), "text.pdf");
    let original = fs::read(&source).unwrap();
    let first = convert_pdf(&source, "pdf_jpg", &options(), &RUN, &quiet).unwrap();
    let second = convert_pdf(&source, "pdf_jpg", &options(), &RUN, &quiet).unwrap();
    assert_eq!(
        (first.file_name().unwrap(), second.file_name().unwrap()),
        ("text_jpg_pages".as_ref(), "text_jpg_pages_2".as_ref())
    );
    assert_eq!(names(&first), ["page-1.jpg", "page-2.jpg", "page-3.jpg"]);
    assert_eq!(fs::read(&source).unwrap(), original);
}

#[test]
fn text_is_extracted_and_scans_are_reported_as_empty() {
    let folder = folder();
    let output = convert_pdf(&fixture(folder.path(), "text.pdf"), "pdf_txt", &options(), &RUN, &quiet).unwrap();
    let text = fs::read_to_string(output).unwrap();
    assert!(text.contains("시트러스 PDF 한글 추출") && text.contains("Citrus page 3"), "{text}");
    assert_eq!(text.matches("\n\u{c}\n").count(), 2);

    let scan = images_to_pdf(&[sample(folder.path())], &options(), &RUN, &quiet).unwrap();
    let message = RefCell::new(String::new());
    let result = run_batch(&[scan], "pdf_txt", &options(), None, &RUN, &|event| {
        if let Event::Entry { message: text, .. } = event {
            *message.borrow_mut() = text;
        }
    });
    assert_eq!(result.succeeded, 1);
    assert!(message.borrow().contains("문자가 없는 PDF"));
}

#[test]
fn broken_and_encrypted_pdfs_explain_themselves_and_leave_nothing() {
    let folder = folder();
    let encrypted = fixture(folder.path(), "encrypted.pdf");
    let broken = folder.path().join("broken.pdf");
    fs::write(&broken, "not a PDF").unwrap();
    assert!(convert_pdf(&encrypted, "pdf_png", &options(), &RUN, &quiet).unwrap_err().to_string().contains("암호"));
    assert!(convert_pdf(&broken, "pdf_png", &options(), &RUN, &quiet).unwrap_err().to_string().contains("손상"));
    assert_eq!(names(folder.path()), ["broken.pdf", "encrypted.pdf"]);
}

#[test]
fn cancelling_a_pdf_rolls_back() {
    let folder = folder();
    let source = fixture(folder.path(), "text.pdf");
    let image = sample(folder.path());
    let before = names(folder.path());
    let cancel = AtomicBool::new(false);
    let stop_at_second = |index: usize, _: usize| cancel.store(index == 2, Ordering::Relaxed);
    assert!(matches!(convert_pdf(&source, "pdf_png", &options(), &cancel, &stop_at_second), Err(Error::Cancelled)));
    cancel.store(false, Ordering::Relaxed);
    let files = [image.clone(), image];
    assert!(matches!(images_to_pdf(&files, &options(), &cancel, &stop_at_second), Err(Error::Cancelled)));
    assert_eq!(names(folder.path()), before);
}

#[test]
fn pdf_work_is_safe_from_several_threads() {
    let folder = folder();
    let source = fixture(folder.path(), "text.pdf");
    let mut outputs: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> =
            (0..4).map(|_| scope.spawn(|| convert_pdf(&source, "pdf_txt", &options(), &RUN, &quiet).unwrap())).collect();
        workers.into_iter().map(|worker| worker.join().unwrap()).collect()
    });
    outputs.sort();
    outputs.dedup();
    assert_eq!(outputs.len(), 4);
}

fn shell(command: &str) -> (PathBuf, Vec<std::ffi::OsString>) {
    if cfg!(windows) {
        ("cmd".into(), vec!["/C".into(), command.into()])
    } else {
        ("sh".into(), vec!["-c".into(), command.into()])
    }
}

#[test]
fn external_process_is_stopped_and_its_error_is_shown() {
    let folder = folder();
    let log = folder.path().join("errors.log");
    let (program, arguments) = shell("echo test error 1>&2 && exit 2");
    let error = run_process(&program, &arguments, &log, &RUN).unwrap_err().to_string();
    assert!(error.contains("(2)") && error.contains("test error"), "{error}");

    let (program, arguments) = if cfg!(windows) {
        ("ping".into(), vec!["-n".into(), "30".into(), "127.0.0.1".into()])
    } else {
        (PathBuf::from("sleep"), vec!["30".into()])
    };
    let (cancel, start) = (AtomicBool::new(false), Instant::now());
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(200));
            cancel.store(true, Ordering::Relaxed);
        });
        assert!(matches!(run_process(&program, &arguments, &log, &cancel), Err(Error::Cancelled)));
    });
    assert!(start.elapsed() < Duration::from_secs(5));
}

/// FFmpeg가 설치된 환경에서만 검사합니다.
#[test]
fn media_conversion_with_real_ffmpeg() {
    let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let Some(ffmpeg) = std::env::split_paths(&path).map(|folder| folder.join(name)).find(|path| path.is_file()) else {
        eprintln!("FFmpeg가 없어 건너뜁니다.");
        return;
    };
    let folder = folder();
    let source = folder.path().join("한글 공백 & $ 오디오.wav");
    let mut content =
        b"RIFF\x64\x06\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x40\x06\0\0".to_vec();
    content.resize(44 + 1600, 0);
    fs::write(&source, &content).unwrap();
    let output = convert_media(&source, "flac", Some(&ffmpeg), &options(), &RUN).unwrap();
    assert!(fs::read(output).unwrap().starts_with(b"fLaC"));
    assert_eq!(fs::read(&source).unwrap(), content);
    let calls = Cell::new(0);
    assert_eq!(run_batch(&[source], "mp3", &options(), None, &RUN, &|_| calls.set(calls.get() + 1)).failed, 1);
    assert_eq!(calls.get(), 1);
}

#[test]
fn quality_changes_the_size_and_results_go_to_the_chosen_folder() {
    let folder = folder();
    let target = folder.path().join("결과");
    fs::create_dir(&target).unwrap();
    let source = folder.path().join("noise.png");
    RgbaImage::from_fn(160, 160, |x, y| Rgba([(x * y) as u8, (x * 7 + y * 13) as u8, (x ^ y) as u8, 255]))
        .save(&source)
        .unwrap();
    let with = |quality| Options { quality, folder: Some(target.clone()), ..options() };
    for format in ["jpg", "webp"] {
        let sizes = [30, 95].map(|quality| {
            let output = convert_image(&source, format, &with(quality), &RUN).unwrap();
            assert_eq!(output.parent(), Some(target.as_path()));
            fs::metadata(output).unwrap().len()
        });
        assert!(sizes[0] * 2 < sizes[1], "{format}: {sizes:?}");
    }
    create_archive(std::slice::from_ref(&source), &with(90), &RUN).unwrap();
    images_to_pdf(std::slice::from_ref(&source), &with(90), &RUN, &quiet).unwrap();
    assert_eq!(names(&target).len(), 6);
    assert_eq!(names(folder.path()), ["noise.png", "결과"]);

    // 지정한 폴더가 사라지면 다른 곳에 저장하지 않고 알립니다.
    fs::remove_dir_all(&target).unwrap();
    let error = convert_image(&source, "png", &with(90), &RUN).unwrap_err();
    assert!(error.to_string().contains("저장 폴더를 찾을 수 없습니다"));
    assert_eq!(names(folder.path()), ["noise.png"]);
}

#[test]
fn pdf_resolution_sets_the_page_size() {
    let folder = folder();
    let source = fixture(folder.path(), "text.pdf");
    let widths = [72, 300].map(|dpi| {
        let output = convert_pdf(&source, "pdf_png", &Options { dpi, ..options() }, &RUN, &quiet).unwrap();
        let page = fs::read_dir(output).unwrap().next().unwrap().unwrap().path();
        load_image(&page).unwrap().width()
    });
    assert!((f64::from(widths[1]) / f64::from(widths[0]) - 300.0 / 72.0).abs() < 0.02, "{widths:?}");
}

#[test]
fn edits_apply_to_images_and_pdfs_but_never_to_the_original() {
    let folder = folder();
    let source = sample(folder.path());
    let original = fs::read(&source).unwrap();
    let mut edit = Edit::default();
    edit.long_edge = Some(20);
    edit.rotate_right();
    edit.crop_to_aspect((80, 40), Some(1.0));
    let edited = Options { edits: [(source.clone(), edit)].into(), ..options() };

    let image = load_image(&convert_image(&source, "png", &edited, &RUN).unwrap()).unwrap();
    assert_eq!(image.dimensions(), (20, 20));
    let whole = load_image(&convert_image(&source, "png", &options(), &RUN).unwrap()).unwrap();
    assert_eq!(whole.dimensions(), (80, 40));

    // 가로 이미지를 세로로 돌리면 PDF 페이지도 세로입니다.
    let mut edit = Edit::default();
    edit.rotate_left();
    let edited = Options { edits: [(source.clone(), edit)].into(), ..options() };
    let document = images_to_pdf(std::slice::from_ref(&source), &edited, &RUN, &quiet).unwrap();
    let pages = convert_pdf(&document, "pdf_png", &options(), &RUN, &quiet).unwrap();
    let page = load_image(&pages.join("page-1.png")).unwrap();
    assert!(page.height() > page.width());
    assert_eq!(fs::read(&source).unwrap(), original);
}

/// 페이지마다 색이 다른 PDF를 만듭니다.
fn colored_pdf(folder: &Path, name: &str, colors: &[[u8; 3]]) -> PathBuf {
    let images: Vec<_> = (0..colors.len())
        .map(|index| {
            let path = folder.join(format!("{name}-{index}.png"));
            image::RgbImage::from_pixel(20, 30, image::Rgb(colors[index])).save(&path).unwrap();
            path
        })
        .collect();
    let document = images_to_pdf(&images, &options(), &RUN, &quiet).unwrap();
    images.iter().for_each(|path| fs::remove_file(path).unwrap());
    let path = folder.join(format!("{name}.pdf"));
    fs::rename(document, &path).unwrap();
    path
}

/// 각 페이지 가운데의 색.
fn page_colors(document: &Path) -> Vec<[u8; 3]> {
    let pages = convert_pdf(document, "pdf_png", &options(), &RUN, &quiet).unwrap();
    let colors = names(&pages)
        .iter()
        .map(|name| {
            let image = load_image(&pages.join(name)).unwrap();
            let pixel = image.get_pixel(image.width() / 2, image.height() / 2);
            [pixel[0], pixel[1], pixel[2]]
        })
        .collect();
    fs::remove_dir_all(pages).unwrap();
    colors
}

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];

#[test]
fn pdfs_are_merged_in_order_and_split_by_range() {
    let folder = folder();
    let first = colored_pdf(folder.path(), "첫째", &[RED, GREEN]);
    let second = colored_pdf(folder.path(), "둘째", &[BLUE]);
    let originals = [fs::read(&first).unwrap(), fs::read(&second).unwrap()];
    let merged = merge_pdfs(&[second.clone(), first.clone(), second.clone()], &options(), &RUN, &quiet).unwrap();
    assert!(merged.file_name().unwrap().to_str().unwrap().starts_with("Citrus_merged_"));
    assert_eq!(page_colors(&merged), [BLUE, RED, GREEN, BLUE]);

    let single = split_pdf(&merged, &options(), &RUN, &quiet).unwrap();
    assert_eq!(names(&single), ["page-1.pdf", "page-2.pdf", "page-3.pdf", "page-4.pdf"]);
    assert_eq!(page_colors(&single.join("page-3.pdf")), [GREEN]);

    let ranges = Options { pages: "2-3, 4".into(), ..options() };
    let parts = split_pdf(&merged, &ranges, &RUN, &quiet).unwrap();
    assert_ne!(parts, single);
    assert_eq!(names(&parts), ["page-2-3.pdf", "page-4.pdf"]);
    assert_eq!(page_colors(&parts.join("page-2-3.pdf")), [RED, GREEN]);

    // 이미지와 문자도 고른 페이지만 처리합니다.
    let images = convert_pdf(&merged, "pdf_jpg", &ranges, &RUN, &quiet).unwrap();
    assert_eq!(names(&images), ["page-2.jpg", "page-3.jpg", "page-4.jpg"]);
    assert_eq!([fs::read(&first).unwrap(), fs::read(&second).unwrap()], originals);
}

#[test]
fn merging_and_splitting_keep_text_and_explain_failures() {
    let folder = folder();
    let source = fixture(folder.path(), "text.pdf");
    let text = |path: &Path| fs::read_to_string(convert_pdf(path, "pdf_txt", &options(), &RUN, &quiet).unwrap()).unwrap();
    let whole = text(&source);
    let merged = merge_pdfs(&[source.clone(), source.clone()], &options(), &RUN, &quiet).unwrap();
    assert_eq!(text(&merged), format!("{whole}\n\u{c}\n{whole}"));

    let before = names(folder.path());
    let locked = fixture(folder.path(), "encrypted.pdf");
    let error = merge_pdfs(&[source.clone(), locked], &options(), &RUN, &quiet).unwrap_err().to_string();
    assert!(error.starts_with("encrypted.pdf: ") && error.contains("암호"), "{error}");
    let beyond = Options { pages: "1-99".into(), ..options() };
    assert!(split_pdf(&source, &beyond, &RUN, &quiet).unwrap_err().to_string().contains("페이지까지"));
    let cancel = AtomicBool::new(false);
    let stop = |_: usize, _: usize| cancel.store(true, Ordering::Relaxed);
    assert!(matches!(split_pdf(&source, &options(), &cancel, &stop), Err(Error::Cancelled)));
    fs::remove_file(folder.path().join("encrypted.pdf")).unwrap();
    assert_eq!(names(folder.path()), before);
}
