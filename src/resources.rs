//! 실행 파일에 포함한 PDFium·폰트·고지 문서.
use std::fs;
use std::io::Read;
use std::path::PathBuf;

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::storage::{config_directory, write_atomic};

include!(concat!(env!("OUT_DIR"), "/embedded.rs"));

pub static FONT_REGULAR: &[u8] = include_bytes!("../assets/fonts/Pretendard-Regular.otf");
pub static FONT_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Pretendard-SemiBold.otf");

/// 앱 정보 창에 표시하는 문서.
pub static NOTICES: &[(&str, &str)] = &[
    ("LICENSE", include_str!("../LICENSE")),
    ("AUTHORS.md", include_str!("../AUTHORS.md")),
    ("THIRD_PARTY_NOTICES.md", include_str!("../THIRD_PARTY_NOTICES.md")),
    ("Pretendard: OFL.txt", include_str!("../assets/fonts/OFL.txt")),
];

fn inflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut content = Vec::new();
    flate2::read::ZlibDecoder::new(data).read_to_end(&mut content)?;
    Ok(content)
}

pub fn hex_digest(content: &[u8]) -> String {
    Sha256::digest(content).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// 포함된 PDFium을 사용자 폴더에 풀고 경로를 반환합니다. 불러오기 전에 매번 내용을 확인합니다.
pub fn pdfium_library() -> Result<PathBuf> {
    let folder = config_directory().join("runtime");
    let path = folder.join(format!("pdfium-{}.{}", &PDFIUM_SHA256[..16], std::env::consts::DLL_EXTENSION));
    let intact = || fs::read(&path).is_ok_and(|content| hex_digest(&content) == PDFIUM_SHA256);
    if intact() {
        return Ok(path);
    }
    let written = write_atomic(&path, &inflate(PDFIUM)?);
    if !intact() {
        let detail = written.err().map(|error| error.to_string()).unwrap_or_default();
        return Err(Error::new(format!("PDF 엔진을 준비하지 못했습니다: {} {detail}", path.display())));
    }
    // 이전 버전이 남긴 엔진은 정리합니다. 사용 중이면 남겨 둡니다.
    for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
        if entry.path() != path && entry.file_name().to_string_lossy().starts_with("pdfium-") {
            let _ = fs::remove_file(entry.path());
        }
    }
    Ok(path)
}

/// 포함된 구성요소의 라이선스 전문을 텍스트 파일로 저장합니다.
pub fn save_licenses() -> Result<PathBuf> {
    let path = config_directory().join("THIRD_PARTY_LICENSES.txt");
    write_atomic(&path, &inflate(LICENSES)?)?;
    Ok(path)
}
