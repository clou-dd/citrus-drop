//! PDF 생성·페이지 이미지화·문자 추출. PDFium은 실행 파일에 포함되어 있습니다.
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use flate2::{Compression, Crc, write::ZlibEncoder};
use image::{ImageFormat, RgbImage};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, TextStr};
use pdfium_render::prelude::{PdfDocument, PdfPageIndex, PdfRenderConfig, Pdfium, PdfiumError, PdfiumInternalError};

use crate::convert::{MAX_PIXELS, load_edited, on_white, timestamp, write_jpeg};
use crate::error::{Error, Result, check_cancel};
use crate::options::Options;
use crate::pages;
use crate::resources;
use crate::storage::{publish_directory, publish_file, stem, temporary_output};

const A4: (f32, f32) = (595.276, 841.89);
const MARGIN: f32 = 24.0;

pub type Progress<'a> = &'a dyn Fn(usize, usize);

fn compress(data: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = ZlibEncoder::new(Vec::with_capacity(data.len() / 2), Compression::default());
    encoder.write_all(data)?;
    Ok(encoder.finish()?)
}

/// 이미지를 무손실로 넣은 A4 페이지를 추가합니다. 방향은 이미지에 맞춥니다.
fn add_page(document: &mut Pdf, tree: Ref, page: Ref, image: &RgbImage) -> Result<()> {
    let (content_id, image_id) = (Ref::new(page.get() + 1), Ref::new(page.get() + 2));
    let (pixels_wide, pixels_high) = (image.width() as f32, image.height() as f32);
    let (page_width, page_height) = if image.width() > image.height() { (A4.1, A4.0) } else { A4 };
    let scale = ((page_width - 2.0 * MARGIN) / pixels_wide).min((page_height - 2.0 * MARGIN) / pixels_high);
    let (width, height) = (pixels_wide * scale, pixels_high * scale);
    let name = Name(b"Image");

    let mut writer = document.page(page);
    writer.media_box(Rect::new(0.0, 0.0, page_width, page_height)).parent(tree).contents(content_id);
    writer.resources().x_objects().pair(name, image_id);
    writer.finish();

    let mut content = Content::new();
    content.transform([width, 0.0, 0.0, height, (page_width - width) / 2.0, (page_height - height) / 2.0]);
    content.x_object(name);
    document.stream(content_id, &content.finish());

    let data = compress(image)?;
    let mut object = document.image_xobject(image_id, &data);
    object.filter(Filter::FlateDecode);
    object.width(image.width() as i32).height(image.height() as i32).bits_per_component(8);
    object.color_space().device_rgb();
    Ok(())
}

pub fn images_to_pdf(files: &[PathBuf], options: &Options, cancel: &AtomicBool, progress: Progress) -> Result<PathBuf> {
    let first = files.first().ok_or_else(|| Error::new("PDF에 넣을 이미지가 없습니다."))?;
    check_cancel(cancel)?;
    let folder = options.output_folder(first)?;
    let temporary = temporary_output(folder)?;
    let output = temporary.path().join("output.pdf");

    let mut document = Pdf::new();
    let (catalog, tree, info) = (Ref::new(1), Ref::new(2), Ref::new(3));
    let pages: Vec<Ref> = (0..files.len() as i32).map(|index| Ref::new(4 + index * 3)).collect();
    document.catalog(catalog).pages(tree);
    document.pages(tree).kids(pages.iter().copied()).count(pages.len() as i32);
    document.document_info(info).title(TextStr("Citrus Drop image PDF")).producer(TextStr("Citrus Drop"));
    for (index, (path, page)) in files.iter().zip(&pages).enumerate() {
        check_cancel(cancel)?;
        progress(index + 1, files.len());
        let image = load_edited(path, options).map_err(|error| match error {
            Error::Message(message) if files.len() > 1 => {
                Error::new(format!("{}: {message}", path.file_name().unwrap_or_default().to_string_lossy()))
            }
            error => error,
        })?;
        add_page(&mut document, tree, *page, &on_white(&image))?;
    }
    check_cancel(cancel)?;
    fs::write(&output, document.finish())?;
    check_cancel(cancel)?;
    let name = if files.len() == 1 { stem(first) + "_converted" } else { format!("Citrus_images_{}", timestamp()) };
    publish_file(&output, folder, &name, "pdf")
}

/// PDFium은 서로 다른 문서여도 동시에 호출하면 안 됩니다. 잠금을 쥔 동안만 사용합니다.
fn pdfium() -> Result<(MutexGuard<'static, ()>, &'static Pdfium)> {
    static LOCK: Mutex<()> = Mutex::new(());
    static PDFIUM: OnceLock<Pdfium> = OnceLock::new();
    let guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(library) = PDFIUM.get() {
        return Ok((guard, library));
    }
    let bindings = Pdfium::bind_to_library(resources::pdfium_library()?)
        .map_err(|error| Error::new(format!("PDF 엔진을 시작하지 못했습니다. ({error:?})")))?;
    Ok((guard, PDFIUM.get_or_init(|| Pdfium::new(bindings))))
}

fn page_error(error: PdfiumError) -> Error {
    Error::new(format!("PDF 페이지를 처리하지 못했습니다. ({error:?})"))
}

fn open_document<'a>(library: &'a Pdfium, input: &Path) -> Result<PdfDocument<'a>> {
    library.load_pdf_from_file(input, None).map_err(|error| match error {
        PdfiumError::IoError(error) => error.into(),
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
            Error::new("암호가 필요한 PDF는 변환할 수 없습니다. 암호를 해제한 파일을 사용해 주세요.")
        }
        _ => Error::new("PDF를 열 수 없습니다. 손상된 파일인지 확인해 주세요."),
    })
}

/// 저장이 끝까지 되었는지 다시 열어 페이지 수로 확인합니다.
fn save_document(library: &Pdfium, document: &PdfDocument, output: &Path) -> Result<()> {
    document.save_to_file(output).map_err(|error| match error {
        PdfiumError::IoError(error) => error.into(),
        error => page_error(error),
    })?;
    if open_document(library, output)?.pages().len() != document.pages().len() {
        return Err(Error::new("PDF를 끝까지 저장하지 못했습니다. 디스크 공간을 확인해 주세요."));
    }
    Ok(())
}

pub fn merge_pdfs(files: &[PathBuf], options: &Options, cancel: &AtomicBool, progress: Progress) -> Result<PathBuf> {
    let first = files.first().ok_or_else(|| Error::new("합칠 PDF가 없습니다."))?;
    check_cancel(cancel)?;
    let folder = options.output_folder(first)?;
    let temporary = temporary_output(folder)?;
    let output = temporary.path().join("output.pdf");
    {
        let (_guard, library) = pdfium()?;
        let mut merged = library.create_new_pdf().map_err(page_error)?;
        for (index, path) in files.iter().enumerate() {
            check_cancel(cancel)?;
            progress(index + 1, files.len());
            let named = |error: Error| match error {
                Error::Message(message) => {
                    Error::new(format!("{}: {message}", path.file_name().unwrap_or_default().to_string_lossy()))
                }
                Error::Cancelled => error,
            };
            let source = open_document(library, path).map_err(named)?;
            let (count, end) = (source.pages().len(), merged.pages().len());
            merged
                .pages_mut()
                .copy_pages_from_document(&source, &format!("1-{count}"), end)
                .map_err(|error| named(page_error(error)))?;
        }
        check_cancel(cancel)?;
        save_document(library, &merged, &output)?;
    }
    check_cancel(cancel)?;
    publish_file(&output, folder, &format!("Citrus_merged_{}", timestamp()), "pdf")
}

/// 입력한 범위마다, 범위가 없으면 페이지마다 PDF를 하나씩 만듭니다.
pub fn split_pdf(input: &Path, options: &Options, cancel: &AtomicBool, progress: Progress) -> Result<PathBuf> {
    check_cancel(cancel)?;
    let folder = options.output_folder(input)?;
    let temporary = temporary_output(folder)?;
    let prepared = temporary.path().join("parts");
    fs::create_dir(&prepared)?;
    {
        let (_guard, library) = pdfium()?;
        let document = open_document(library, input)?;
        let count = document.pages().len() as usize;
        let mut parts = pages::resolve(&options.pages, count)?;
        if parts.is_empty() {
            parts.extend((1..=count).map(|page| (page, page)));
        }
        let digits = count.to_string().len();
        for (index, (first, last)) in parts.iter().enumerate() {
            check_cancel(cancel)?;
            progress(index + 1, parts.len());
            let mut part = library.create_new_pdf().map_err(page_error)?;
            part.pages_mut().copy_pages_from_document(&document, &format!("{first}-{last}"), 0).map_err(page_error)?;
            let name = if first == last {
                format!("page-{first:0digits$}.pdf")
            } else {
                format!("page-{first:0digits$}-{last:0digits$}.pdf")
            };
            save_document(library, &part, &prepared.join(name))?;
        }
    }
    check_cancel(cancel)?;
    publish_directory(&prepared, folder, &format!("{}_split", stem(input)))
}

/// PNG에 해상도(pHYs)를 기록합니다. image 크레이트의 PNG 인코더에는 이 설정이 없습니다.
fn write_png(image: &RgbImage, dpi: u16, mut output: impl Write) -> Result<()> {
    const AFTER_HEADER: usize = 33; // 서명 8바이트 + IHDR 25바이트
    let mut content = std::io::Cursor::new(Vec::new());
    image.write_to(&mut content, ImageFormat::Png).map_err(|error| Error::new(error.to_string()))?;
    let content = content.into_inner();
    let per_meter = (f64::from(dpi) / 0.0254).round() as u32;
    let mut chunk = b"pHYs".to_vec();
    chunk.extend(per_meter.to_be_bytes());
    chunk.extend(per_meter.to_be_bytes());
    chunk.push(1);
    let mut crc = Crc::new();
    crc.update(&chunk);
    output.write_all(&content[..AFTER_HEADER])?;
    output.write_all(&9u32.to_be_bytes())?;
    output.write_all(&chunk)?;
    output.write_all(&crc.sum().to_be_bytes())?;
    output.write_all(&content[AFTER_HEADER..])?;
    Ok(())
}

pub fn convert_pdf(
    input: &Path,
    target: &str,
    options: &Options,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<PathBuf> {
    let extension = match target {
        "pdf_png" => "png",
        "pdf_jpg" => "jpg",
        "pdf_txt" => "txt",
        _ => return Err(Error::new("지원하지 않는 PDF 출력 형식입니다.")),
    };
    check_cancel(cancel)?;
    let folder = options.output_folder(input)?;
    let temporary = temporary_output(folder)?;
    let prepared = temporary.path().join("pages");
    let text_output = temporary.path().join("output.txt");
    {
        let (_guard, library) = pdfium()?;
        let document = open_document(library, input)?;
        let count = document.pages().len() as usize;
        if count == 0 {
            return Err(Error::new("PDF에 페이지가 없습니다."));
        }
        fs::create_dir(&prepared)?;
        let digits = count.to_string().len();
        let mut texts = Vec::new();
        let mut selected: BTreeSet<usize> =
            pages::resolve(&options.pages, count)?.into_iter().flat_map(|(first, last)| first..=last).collect();
        if selected.is_empty() {
            selected.extend(1..=count);
        }
        for (index, number) in selected.iter().enumerate() {
            check_cancel(cancel)?;
            progress(index + 1, selected.len());
            let page = document.pages().get((number - 1) as PdfPageIndex).map_err(page_error)?;
            if extension == "txt" {
                texts.push(page.text().map_err(page_error)?.all().replace("\r\n", "\n").replace('\r', "\n"));
                continue;
            }
            let scale = f32::from(options.dpi) / 72.0;
            let (width, height) = ((page.width().value * scale).ceil(), (page.height().value * scale).ceil());
            if !(width >= 1.0 && height >= 1.0 && f64::from(width) * f64::from(height) <= MAX_PIXELS as f64) {
                return Err(Error::new(
                    "PDF 페이지가 너무 크거나 페이지 크기가 올바르지 않습니다. 설정에서 더 낮은 해상도를 선택해 보세요.",
                ));
            }
            let config = PdfRenderConfig::new().set_fixed_size(width as i32, height as i32);
            let bitmap = page.render_with_config(&config).map_err(page_error)?;
            let pixels =
                bitmap.as_rgba_bytes().as_chunks::<4>().0.iter().flat_map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect();
            let image = RgbImage::from_raw(width as u32, height as u32, pixels)
                .ok_or_else(|| Error::new("PDF 페이지 이미지의 크기가 올바르지 않습니다."))?;
            let mut output = BufWriter::new(File::create(prepared.join(format!("page-{:0digits$}.{extension}", number)))?);
            if extension == "jpg" {
                write_jpeg(&image, &mut output, options.quality, Some(options.dpi))
                    .map_err(|error| Error::new(error.to_string()))?;
            } else {
                write_png(&image, options.dpi, &mut output)?;
            }
            output.flush()?;
        }
        if extension == "txt" {
            let has_text = texts.iter().any(|text| !text.trim().is_empty());
            fs::write(&text_output, if has_text { texts.join("\n\u{c}\n") } else { String::new() })?;
        }
    }
    check_cancel(cancel)?;
    if extension == "txt" {
        return publish_file(&text_output, folder, &(stem(input) + "_converted"), "txt");
    }
    publish_directory(&prepared, folder, &format!("{}_{extension}_pages", stem(input)))
}
