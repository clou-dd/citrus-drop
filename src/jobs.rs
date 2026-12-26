//! 화면에서 호출하는 일괄 처리. 진행·기록 콜백은 호출한 작업 스레드에서 실행됩니다.
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::convert::{convert_image, convert_media, create_archive};
use crate::error::{Error, Result, check_cancel};
use crate::models::{FileKind, available_operations, file_kind};
use crate::options::Options;
use crate::pdf::{convert_pdf, images_to_pdf, merge_pdfs, split_pdf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BatchResult {
    pub succeeded: usize,
    pub failed: usize,
    pub cancelled: bool,
}

pub enum Event {
    /// 전체 작업에서 끝난 비율(0~1)과 지금 하는 일.
    Progress { message: String, done: f32 },
    /// 결과 파일의 위치 또는 실패 이유.
    Entry { message: String, failed: bool },
}

pub fn run_batch(
    files: &[PathBuf],
    operation: &str,
    options: &Options,
    ffmpeg: Option<&Path>,
    cancel: &AtomicBool,
    report: &dyn Fn(Event),
) -> BatchResult {
    let mut result = BatchResult::default();
    let outcome = run(files, operation, options, ffmpeg, cancel, report, &mut result);
    match outcome {
        Ok(()) => {}
        Err(Error::Cancelled) => result.cancelled = true,
        Err(Error::Message(message)) => {
            result.failed += 1;
            report(Event::Entry { message, failed: true });
        }
    }
    result
}

fn run(
    files: &[PathBuf],
    operation: &str,
    options: &Options,
    ffmpeg: Option<&Path>,
    cancel: &AtomicBool,
    report: &dyn Fn(Event),
    result: &mut BatchResult,
) -> Result<()> {
    let supported = available_operations(files, ffmpeg.is_some_and(Path::is_file)).iter().any(|item| item.id == operation);
    if !supported || operation == "path" {
        return Err(Error::new("이 파일 조합에서는 선택한 작업을 지원하지 않습니다."));
    }
    // 파일 하나씩 처리하는 작업에서 지금까지 끝난 파일 수.
    let finished = Cell::new(0);
    let parts = if matches!(operation, "pdf" | "pdf_merge") { 1 } else { files.len() };
    let page_progress = |index: usize, total: usize| {
        let done = (finished.get() as f32 + (index - 1) as f32 / total as f32) / parts as f32;
        report(Event::Progress { message: format!("페이지 처리 {index} / {total}"), done });
    };
    let mut completed = |output: PathBuf| {
        result.succeeded += 1;
        let empty = operation == "pdf_txt" && output.metadata().is_ok_and(|data| data.len() == 0);
        let note = if empty { " (문자가 없는 PDF입니다. OCR은 지원하지 않습니다.)" } else { "" };
        report(Event::Entry { message: format!("{}{note}", output.display()), failed: false });
    };
    check_cancel(cancel)?;
    match operation {
        "zip" => completed(create_archive(files, options, cancel)?),
        "pdf_merge" => completed(merge_pdfs(files, options, cancel, &page_progress)?),
        "pdf" => completed(images_to_pdf(files, options, cancel, &page_progress)?),
        _ => {
            let mut failures = 0;
            for (index, input) in files.iter().enumerate() {
                let name = input.file_name().unwrap_or_default().to_string_lossy();
                let output = check_cancel(cancel).and_then(|()| {
                    finished.set(index);
                    let message = format!("{} / {}  {name}", index + 1, files.len());
                    report(Event::Progress { message, done: index as f32 / parts as f32 });
                    match file_kind(input) {
                        FileKind::Pdf if operation == "pdf_split" => split_pdf(input, options, cancel, &page_progress),
                        FileKind::Pdf => convert_pdf(input, operation, options, cancel, &page_progress),
                        FileKind::Image => convert_image(input, operation, options, cancel),
                        _ => convert_media(input, operation, ffmpeg, options, cancel),
                    }
                });
                match output {
                    Ok(output) => completed(output),
                    Err(Error::Cancelled) => {
                        result.failed = failures;
                        return Err(Error::Cancelled);
                    }
                    Err(Error::Message(message)) => {
                        failures += 1;
                        report(Event::Entry { message: format!("{name}: {message}"), failed: true });
                    }
                }
            }
            result.failed = failures;
        }
    }
    Ok(())
}
