//! 변환 결과에 영향을 주는 설정. 기본 창과 원형 메뉴가 함께 사용합니다.
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::edit::Edit;
use crate::error::{Error, Result};
use crate::storage::parent_folder;

/// 설정 창에서 고를 수 있는 값입니다.
pub const QUALITIES: [(u8, &str); 4] = [(60, "작은 용량 60"), (75, "균형 75"), (90, "고품질 90"), (100, "최고 100")];
pub const RESOLUTIONS: [(u16, &str); 3] = [(72, "72 DPI"), (150, "150 DPI"), (300, "300 DPI")];

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// JPG와 WebP의 품질, 1~100.
    pub quality: u8,
    /// PDF 페이지를 이미지로 만들 때의 해상도.
    pub dpi: u16,
    /// 비어 있으면 원본과 같은 폴더에 저장합니다.
    pub folder: Option<PathBuf>,
    /// 이미지별 편집. 기본 창의 작업에만 사용하고 저장하지 않습니다.
    pub edits: HashMap<PathBuf, Edit>,
    /// 처리할 PDF 페이지 범위. 비어 있으면 전체이며 저장하지 않습니다.
    pub pages: String,
}

impl Default for Options {
    fn default() -> Self {
        Self { quality: 90, dpi: 150, folder: None, edits: HashMap::new(), pages: String::new() }
    }
}

impl Options {
    /// 결과를 저장할 폴더. 지정한 폴더가 없으면 원본 폴더로 바꾸지 않고 알립니다.
    pub fn output_folder<'a>(&'a self, input: &'a Path) -> Result<&'a Path> {
        match &self.folder {
            Some(folder) if !folder.is_dir() => Err(Error::new(format!(
                "저장 폴더를 찾을 수 없습니다. 설정에서 저장 위치를 다시 선택해 주세요. ({})",
                folder.display()
            ))),
            Some(folder) => Ok(folder),
            None => Ok(parent_folder(input)),
        }
    }
}
