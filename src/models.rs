//! 지원 형식과 메뉴 규칙. 화면 코드와 독립적으로 사용할 수 있습니다.
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operation {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileKind {
    Image,
    Video,
    Audio,
    Pdf,
    Other,
}

const fn operation(id: &'static str, label: &'static str, description: &'static str) -> Operation {
    Operation { id, label, description }
}

const IMAGE: &[Operation] = &[
    operation("png", "PNG", "투명 배경 유지"),
    operation("jpg", "JPG", "흰 배경"),
    operation("bmp", "BMP", "흰 배경"),
    operation("tiff", "TIFF", "정지 이미지"),
    operation("gif", "GIF", "첫 프레임, 색상 축소"),
    operation("webp", "WebP", "투명 배경 유지"),
    operation("pdf", "PDF 만들기", "목록 순서대로 하나의 PDF"),
];
const PDF: &[Operation] = &[
    operation("pdf_png", "PNG", "페이지를 이미지로"),
    operation("pdf_jpg", "JPG", "페이지를 이미지로"),
    operation("pdf_txt", "TXT", "문자 추출, OCR 제외"),
    operation("pdf_split", "PDF 분할", "여러 PDF로 나누기"),
];
const PDFS: &[Operation] = &[operation("pdf_merge", "PDF 합치기", "목록 순서대로 하나의 PDF")];
const VIDEO: &[Operation] = &[operation("mp4", "MP4", "H.264 / AAC"), operation("webm", "WebM", "VP9 / Opus")];
const AUDIO: &[Operation] = &[
    operation("mp3", "MP3", "오디오 변환, 추출"),
    operation("wav", "WAV", "PCM 오디오"),
    operation("flac", "FLAC", "무손실 오디오"),
    operation("ogg", "OGG", "Vorbis 오디오"),
];
const ANY: &[Operation] =
    &[operation("zip", "ZIP", "선택한 파일을 하나로 압축"), operation("path", "경로 복사", "파일 전체 경로 복사")];

pub fn file_kind(path: &Path) -> FileKind {
    let extension = path.extension().and_then(|value| value.to_str()).unwrap_or_default().to_ascii_lowercase();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "bmp" | "tif" | "tiff" | "gif" | "webp" => FileKind::Image,
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "wmv" | "m4v" => FileKind::Video,
        "mp3" | "m4a" | "wav" | "flac" | "ogg" | "opus" | "aiff" | "aif" | "wma" => FileKind::Audio,
        "pdf" => FileKind::Pdf,
        _ => FileKind::Other,
    }
}

/// 로컬 일반 파일만 선택 순서대로 반환합니다. 폴더와 중복은 제외합니다.
pub fn normalize_files(paths: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    paths
        .into_iter()
        .filter_map(|path| std::path::absolute(path).ok())
        .filter(|path| path.is_file())
        .filter(|path| {
            seen.insert(if cfg!(windows) {
                path.to_string_lossy().to_lowercase().into()
            } else {
                path.clone().into_os_string()
            })
        })
        .collect()
}

pub fn available_operations(files: &[PathBuf], has_ffmpeg: bool) -> Vec<Operation> {
    let Some(first) = files.first() else { return Vec::new() };
    let kind = file_kind(first);
    let specific: &[&[Operation]] = match kind {
        _ if files.iter().any(|path| file_kind(path) != kind) => &[],
        FileKind::Image => &[IMAGE],
        FileKind::Pdf if files.len() > 1 => &[PDF, PDFS],
        FileKind::Pdf => &[PDF],
        FileKind::Video if has_ffmpeg => &[VIDEO, AUDIO],
        FileKind::Audio if has_ffmpeg => &[AUDIO],
        _ => &[],
    };
    specific.iter().chain(&[ANY]).flat_map(|group| group.iter().copied()).collect()
}
