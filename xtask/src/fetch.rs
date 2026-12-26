//! 빌드에 필요한 원본 폰트·PDFium을 고정된 버전과 SHA-256으로 준비하고 라이선스 전문을 모읍니다.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::{Result, digest};

/// Pretendard v1.3.9
const FONT_URL: &str = "https://raw.githubusercontent.com/orioncactus/pretendard/5c41199ea0024a9e0b2cb31735265056e5472d76/packages/pretendard/dist/public/static";
const FONTS: [(&str, &str); 3] = [
    ("Pretendard-Regular.otf", "3ffbacde6ab8411f1d2db54bb9b1f0b3ee2a738932033722cf0388c06aed1c93"),
    ("Pretendard-SemiBold.otf", "c89bc43027dc7cde5726e96223376f8eec09302b2fc1f8147fd5b57cfc376118"),
    ("Pretendard-Bold.otf", "2e91915fab54df71cc9598ebf608b2bdb54c6fe3c066ac61dff0bc44fca71cc7"),
];
/// Cargo.toml의 pdfium_7881과 같은 버전이어야 합니다.
const PDFIUM_URL: &str = "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F7881";
const PDFIUM: [(&str, &str, &str); 2] = [
    ("pdfium-win-x64.tgz", "73cc0de638ac2095e7445bf56a38200a5b7c7ca0e9f4ba144598f2457377ac08", "bin/pdfium.dll"),
    ("pdfium-linux-x64.tgz", "1470e21b8b4a3b4ad7f85684e2da11d94f3b69a86d81dee11b9b6709d927ac1d", "lib/libpdfium.so"),
];
const TARGET: &str = "x86_64-pc-windows-msvc";

fn download(url: &str, target: &Path, expected: &str) -> Result<()> {
    if fs::read(target).is_ok_and(|content| digest(&content) == expected) {
        return Ok(());
    }
    let temporary = target.with_extension("download");
    let status =
        Command::new("curl").args(["-fsSL", "--retry", "3", "--max-time", "180", "-o"]).arg(&temporary).arg(url).status()?;
    if !status.success() {
        return Err(format!("다운로드하지 못했습니다: {url}").into());
    }
    if digest(&fs::read(&temporary)?) != expected {
        fs::remove_file(&temporary)?;
        return Err(format!("SHA-256이 다릅니다: {url}").into());
    }
    fs::rename(temporary, target)?;
    Ok(())
}

/// 실행 파일에 들어가는 크레이트만 추립니다. 빌드·테스트 전용 의존성은 제외합니다.
fn runtime_packages(metadata: &Value) -> Result<Vec<&Value>> {
    let packages: BTreeMap<&str, &Value> = metadata["packages"]
        .as_array()
        .ok_or("cargo metadata")?
        .iter()
        .filter_map(|package| Some((package["id"].as_str()?, package)))
        .collect();
    let nodes: BTreeMap<&str, &Value> = metadata["resolve"]["nodes"]
        .as_array()
        .ok_or("cargo metadata")?
        .iter()
        .filter_map(|node| Some((node["id"].as_str()?, node)))
        .collect();
    let root = metadata["resolve"]["root"].as_str().ok_or("cargo metadata")?;
    let (mut pending, mut seen) = (vec![root], BTreeSet::new());
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        for dependency in nodes[id]["deps"].as_array().into_iter().flatten() {
            let normal = dependency["dep_kinds"].as_array().into_iter().flatten().any(|kind| kind["kind"].is_null());
            if normal && let Some(package) = dependency["pkg"].as_str() {
                pending.push(package);
            }
        }
    }
    seen.remove(root);
    Ok(seen.into_iter().map(|id| packages[id]).collect())
}

fn license_texts(folder: &Path) -> Result<Vec<String>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        if name == "licenses" && path.is_dir() {
            paths.extend(fs::read_dir(&path)?.flatten().map(|entry| entry.path()));
        } else if ["license", "licence", "copying", "notice", "copyright", "unlicense"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
        {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths.iter().filter(|path| path.is_file()).filter_map(|path| fs::read_to_string(path).ok()).collect())
}

fn collect_licenses(root: &Path, vendor: &Path) -> Result<String> {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version=1", "--locked", "--filter-platform", TARGET])
        .current_dir(root)
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let mut summary = Vec::new();
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for package in runtime_packages(&metadata)? {
        let text = |key: &str| package[key].as_str().unwrap_or_default();
        let name = format!("{} {}", text("name"), text("version"));
        summary.push(format!("{name}: {} ({})", text("license"), text("repository")));
        for license in license_texts(Path::new(text("manifest_path")).parent().ok_or("manifest_path")?)? {
            texts.entry(license.replace("\r\n", "\n").trim().to_owned()).or_default().push(name.clone());
        }
    }
    let mut pdfium = vec![vendor.join("pdfium/LICENSE")];
    pdfium.extend(fs::read_dir(vendor.join("pdfium/licenses"))?.flatten().map(|entry| entry.path()));
    pdfium.sort();
    for path in pdfium {
        let name = format!("PDFium: {}", path.file_name().unwrap_or_default().to_string_lossy());
        texts.entry(String::from_utf8_lossy(&fs::read(&path)?).trim().to_owned()).or_default().push(name);
    }
    let mut result = format!("Citrus Drop에 포함된 외부 구성요소\n\n{}\n", summary.join("\n"));
    for (text, names) in texts {
        result.push_str(&format!("\n{}\n{}\n\n{text}\n", "=".repeat(72), names.join(", ")));
    }
    Ok(result)
}

pub fn run(root: &Path) -> Result<()> {
    let (fonts, vendor) = (root.join("assets/fonts"), root.join("vendor"));
    fs::create_dir_all(vendor.join("pdfium"))?;
    for (name, expected) in FONTS {
        download(&format!("{FONT_URL}/{name}"), &fonts.join(name), expected)?;
    }
    for (name, expected, library) in PDFIUM {
        let archive = vendor.join(name);
        download(&format!("{PDFIUM_URL}/{name}"), &archive, expected)?;
        // 드라이브 문자(C:)를 원격 호스트로 해석하는 tar가 있어 상대 경로로 실행합니다.
        let status = Command::new("tar")
            .current_dir(&vendor)
            .args(["-xzf", name, "-C", "pdfium", "LICENSE", "licenses", library])
            .status()?;
        if !status.success() {
            return Err(format!("압축을 풀지 못했습니다: {name}").into());
        }
        let file = Path::new(library).file_name().ok_or("library")?;
        fs::rename(vendor.join("pdfium").join(library), vendor.join(file))?;
    }
    fs::write(vendor.join("THIRD_PARTY_LICENSES.txt"), collect_licenses(root, &vendor)?)?;
    println!("Pretendard v1.3.9, PDFium 7881, 라이선스 전문이 준비되었습니다.");
    Ok(())
}
