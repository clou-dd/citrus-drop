//! 결과 파일 보호, 임시 폴더, 사용자 설정.
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use tempfile::TempDir;

use crate::error::{Error, Result};
use crate::options::Options;

const MAX_NAMES: u32 = 10_000;

/// 실행 파일이 있는 폴더.
pub fn app_directory() -> PathBuf {
    std::env::current_exe().ok().and_then(|path| path.parent().map(Path::to_path_buf)).unwrap_or_default()
}

pub fn config_directory() -> PathBuf {
    let base = std::env::var_os(if cfg!(windows) { "LOCALAPPDATA" } else { "XDG_CONFIG_HOME" });
    base.filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".config")))
        .unwrap_or_else(std::env::temp_dir)
        .join("CitrusDrop")
}

/// 원본과 같은 볼륨에 작업 공간을 만듭니다. 완료·실패·취소 후 Drop에서 정리합니다.
pub fn temporary_output(folder: &Path) -> Result<TempDir> {
    Ok(tempfile::Builder::new().prefix(".citrus-drop-").tempdir_in(folder)?)
}

pub fn parent_folder(path: &Path) -> &Path {
    path.parent().unwrap_or(Path::new("."))
}

pub fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// 기존 대상을 덮어쓰지 않고 옮깁니다. std::fs::rename은 덮어쓰므로 사용하지 않습니다.
#[cfg(windows)]
fn move_file_exclusive(source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW};
    use windows::core::PCWSTR;
    let wide = |path: &Path| path.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
    let (source, destination) = (wide(source), wide(destination));
    // SAFETY: 두 경로 버퍼는 호출이 끝날 때까지 살아 있고 NUL로 끝납니다.
    unsafe { MoveFileExW(PCWSTR(source.as_ptr()), PCWSTR(destination.as_ptr()), MOVE_FILE_FLAGS(0)) }
        .map_err(|_| io::Error::last_os_error())
}

#[cfg(not(windows))]
fn move_file_exclusive(source: &Path, destination: &Path) -> io::Result<()> {
    fs::hard_link(source, destination)?;
    fs::remove_file(source)
}

fn numbered(stem: &str, index: u32) -> String {
    if index == 1 { stem.to_owned() } else { format!("{stem}_{index}") }
}

pub fn publish_file(source: &Path, folder: &Path, stem: &str, extension: &str) -> Result<PathBuf> {
    for index in 1..MAX_NAMES {
        let destination = folder.join(format!("{}.{extension}", numbered(stem, index)));
        match move_file_exclusive(source, &destination) {
            Ok(()) => return Ok(destination),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) if error.kind() == ErrorKind::PermissionDenied && destination.exists() => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(Error::new("출력 파일 이름이 너무 많이 중복됩니다."))
}

/// 새 결과 폴더를 배타적으로 확보한 뒤 준비된 페이지 파일을 옮깁니다.
pub fn publish_directory(prepared: &Path, folder: &Path, stem: &str) -> Result<PathBuf> {
    for index in 1..MAX_NAMES {
        let destination = folder.join(numbered(stem, index));
        match fs::create_dir(&destination) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
        let mut moved = Vec::new();
        let result = (|| -> io::Result<()> {
            for entry in fs::read_dir(prepared)? {
                let entry = entry?;
                let output = destination.join(entry.file_name());
                move_file_exclusive(&entry.path(), &output)?;
                moved.push(output);
            }
            Ok(())
        })();
        if let Err(error) = result {
            // 이 작업이 만든 파일만 정리합니다. 다른 프로세스가 넣은 파일은 지우지 않습니다.
            for output in moved {
                let _ = fs::remove_file(output);
            }
            let _ = fs::remove_dir(&destination);
            return Err(error.into());
        }
        return Ok(destination);
    }
    Err(Error::new("출력 폴더 이름이 너무 많이 중복됩니다."))
}

/// 같은 폴더의 임시 파일에 먼저 쓰고 한 번에 교체합니다.
pub fn write_atomic(path: &Path, content: &[u8]) -> io::Result<()> {
    let folder = parent_folder(path);
    fs::create_dir_all(folder)?;
    let mut temporary = tempfile::Builder::new().prefix("citrus-").suffix(".tmp").tempfile_in(folder)?;
    temporary.write_all(content)?;
    temporary.persist(path)?;
    Ok(())
}

pub struct Settings {
    pub directory: PathBuf,
    data: Map<String, Value>,
}

impl Settings {
    pub fn load(directory: PathBuf) -> Self {
        let mut data = match fs::read(directory.join("settings.json")).map(|text| serde_json::from_slice(&text)) {
            Ok(Ok(Value::Object(data))) => data,
            _ => Map::new(),
        };
        // 초기 C# 버전에서 선택했던 FFmpeg 경로를 이어서 사용합니다.
        if data.get("ffmpeg").and_then(Value::as_str).is_none_or(str::is_empty)
            && let Ok(text) = fs::read_to_string(directory.join("ffmpeg-path.txt"))
        {
            data.insert("ffmpeg".into(), text.trim_start_matches('\u{feff}').trim().into());
        }
        Self { directory, data }
    }

    pub fn ffmpeg(&self) -> Option<PathBuf> {
        let configured = self.data.get("ffmpeg").and_then(Value::as_str).filter(|path| !path.is_empty()).map(PathBuf::from);
        let bundled = app_directory().join("tools").join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
        configured.into_iter().chain([bundled]).find(|path| path.is_file())
    }

    pub fn save_ffmpeg(&mut self, executable: &Path) -> Result<()> {
        let executable = std::path::absolute(executable)?;
        if !executable.is_file() {
            return Err(Error::new("FFmpeg 실행 파일을 찾을 수 없습니다."));
        }
        self.save([("ffmpeg", executable.to_string_lossy().into())])
    }

    pub fn options(&self) -> Options {
        let default = Options::default();
        let number = |key| self.data.get(key).and_then(Value::as_u64);
        Options {
            quality: number("quality")
                .filter(|value| (1..=100).contains(value))
                .map_or(default.quality, |value| value as u8),
            dpi: number("pdf_dpi").filter(|value| (36..=600).contains(value)).map_or(default.dpi, |value| value as u16),
            folder: self
                .data
                .get("output_folder")
                .and_then(Value::as_str)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from),
            ..default
        }
    }

    pub fn save_options(&mut self, options: &Options) -> Result<()> {
        let folder = options.folder.as_ref().map(|folder| folder.to_string_lossy().into_owned());
        self.save([("quality", options.quality.into()), ("pdf_dpi", options.dpi.into()), ("output_folder", folder.into())])
    }

    /// 알지 못하는 항목은 그대로 두고, 저장에 성공했을 때만 메모리의 값을 바꿉니다.
    fn save<const N: usize>(&mut self, entries: [(&str, Value); N]) -> Result<()> {
        let mut data = self.data.clone();
        data.extend(entries.map(|(key, value)| (key.to_owned(), value)));
        let text = serde_json::to_vec_pretty(&data).map_err(|error| Error::new(error.to_string()))?;
        write_atomic(&self.directory.join("settings.json"), &text)?;
        self.data = data;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publish_skips_existing_file_and_directory() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        fs::create_dir(root.join("out.txt")).unwrap();
        fs::write(root.join("out_2.txt"), "keep").unwrap();
        fs::write(root.join("temporary"), "new").unwrap();
        let output = publish_file(&root.join("temporary"), root, "out", "txt").unwrap();
        assert_eq!(output, root.join("out_3.txt"));
        assert_eq!(fs::read_to_string(root.join("out_2.txt")).unwrap(), "keep");
        assert!(root.join("out.txt").is_dir());
    }

    #[test]
    fn publish_pages_preserves_existing_empty_folder() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        fs::create_dir(root.join("pages")).unwrap();
        fs::create_dir(root.join("prepared")).unwrap();
        fs::write(root.join("prepared/page-1.png"), "new").unwrap();
        let output = publish_directory(&root.join("prepared"), root, "pages").unwrap();
        assert_eq!(output, root.join("pages_2"));
        assert_eq!(fs::read_dir(root.join("pages")).unwrap().count(), 0);
        assert_eq!(fs::read(output.join("page-1.png")).unwrap(), b"new");
    }

    #[test]
    fn settings_migrate_and_save() {
        let folder = tempfile::tempdir().unwrap();
        let executable = folder.path().join("ffmpeg.exe");
        fs::write(&executable, "").unwrap();
        fs::write(folder.path().join("ffmpeg-path.txt"), format!("\u{feff}{}\n", executable.display())).unwrap();
        let mut settings = Settings::load(folder.path().into());
        assert_eq!(settings.ffmpeg().as_ref(), Some(&executable));
        settings.save_ffmpeg(&executable).unwrap();
        fs::remove_file(folder.path().join("ffmpeg-path.txt")).unwrap();
        assert_eq!(Settings::load(folder.path().into()).ffmpeg(), Some(executable));
        assert!(fs::read_dir(folder.path()).unwrap().all(|entry| entry.unwrap().path().extension() != Some("tmp".as_ref())));
    }

    #[test]
    fn options_are_saved_with_other_settings_and_bad_values_ignored() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        fs::write(&path, r#"{"later": 1, "quality": 0, "pdf_dpi": "x"}"#).unwrap();
        let mut settings = Settings::load(folder.path().into());
        assert_eq!(settings.options(), Options::default());
        let options = Options { quality: 60, dpi: 300, folder: Some(folder.path().into()), ..Options::default() };
        settings.save_options(&options).unwrap();
        assert_eq!(Settings::load(folder.path().into()).options(), options);
        assert!(fs::read_to_string(&path).unwrap().contains("\"later\": 1"));
        settings.save_options(&Options::default()).unwrap();
        assert_eq!(Settings::load(folder.path().into()).options().folder, None);
    }

    #[test]
    fn broken_settings_fall_back_to_defaults() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("settings.json"), "[1").unwrap();
        assert_eq!(Settings::load(folder.path().into()).ffmpeg(), None);
    }
}
