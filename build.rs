//! UI를 컴파일하고, PDFium과 라이선스 전문을 압축해 실행 파일에 넣을 준비를 합니다.
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::{env, fs};

use sha2::{Digest, Sha256};

fn main() {
    let windows = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let library = if windows { "vendor/pdfium.dll" } else { "vendor/libpdfium.so" };
    let output = env::var("OUT_DIR").expect("OUT_DIR");
    let output = Path::new(&output);

    let mut source = String::new();
    for (name, path) in [("PDFIUM", library), ("LICENSES", "vendor/THIRD_PARTY_LICENSES.txt")] {
        println!("cargo::rerun-if-changed={path}");
        let content =
            fs::read(path).unwrap_or_else(|_| panic!("{path} 파일이 없습니다. 먼저 `cargo xtask fetch`를 실행하세요."));
        let digest: String = Sha256::digest(&content).iter().map(|byte| format!("{byte:02x}")).collect();
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        encoder.write_all(&content).expect("compress");
        fs::write(output.join(name), encoder.finish().expect("compress")).expect("write");
        writeln!(source, "static {name}: &[u8] = include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}\"));").expect("write");
        if name == "PDFIUM" {
            writeln!(source, "const PDFIUM_SHA256: &str = \"{digest}\";").expect("write");
        }
    }
    fs::write(output.join("embedded.rs"), source).expect("write");

    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent-dark".into())
        .embed_resources(slint_build::EmbedResourcesKind::EmbedFiles)
        .with_debug_info(env::var("PROFILE").as_deref() == Ok("debug"));
    slint_build::compile_with_config("ui/main.slint", config).expect("ui/main.slint");

    if windows {
        println!("cargo::rerun-if-changed=assets/icon.ico");
        println!("cargo::rerun-if-changed=assets/app.manifest");
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon_with_id("assets/icon.ico", "1")
            .set_manifest_file("assets/app.manifest")
            .set("ProductName", "Citrus Drop")
            .set("FileDescription", "Citrus Drop")
            .set("LegalCopyright", "MIT License, clou-dd");
        resource.compile().expect("Windows resources");
    }
}
