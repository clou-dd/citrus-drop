//! 검증한 Windows 빌드를 프리릴리즈로 게시합니다. 이미 공개한 버전의 파일은 바꾸지 않습니다.
use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::{Result, digest};

const EXECUTABLE: &str = "CitrusDrop.exe";
const CHECKSUM: &str = "SHA256SUMS.txt";

/// 테스트에서 GitHub 호출을 대신할 수 있게 분리합니다.
pub trait GitHub {
    /// 초안을 포함한 전체 릴리스에서 태그를 찾습니다.
    fn release(&mut self, tag: &str) -> Result<Option<Value>>;
    fn run(&mut self, arguments: &[String]) -> Result<()>;
}

struct Gh {
    repository: String,
}

impl GitHub for Gh {
    fn release(&mut self, tag: &str) -> Result<Option<Value>> {
        for page in 1.. {
            let output = Command::new("gh")
                .args(["api", &format!("repos/{}/releases?per_page=100&page={page}", self.repository)])
                .output()?;
            if !output.status.success() {
                return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
            }
            let releases: Vec<Value> = serde_json::from_slice(&output.stdout)?;
            let last = releases.len() < 100;
            let found = releases.into_iter().find(|release| release["tag_name"] == tag);
            if found.is_some() || last {
                return Ok(found);
            }
        }
        unreachable!()
    }

    fn run(&mut self, arguments: &[String]) -> Result<()> {
        let status = Command::new("gh").args(arguments).args(["--repo", &self.repository]).status()?;
        if status.success() { Ok(()) } else { Err(format!("gh {} 실패", arguments.join(" ")).into()) }
    }
}

fn strings(arguments: &[&str]) -> Vec<String> {
    arguments.iter().map(|argument| argument.to_string()).collect()
}

fn normalized(text: &str) -> String {
    text.replace("\r\n", "\n").trim().to_owned()
}

fn publish(root: &Path, version: &str, commit: &str, github: &mut dyn GitHub) -> Result<()> {
    let tag = format!("v{version}");
    let notes = root.join(format!("docs/releases/{tag}.md"));
    let notes_path = notes.to_string_lossy().into_owned();
    let existing = github.release(&tag)?;
    if let Some(release) = existing.as_ref().filter(|release| release["draft"] == false) {
        if let Ok(text) = fs::read_to_string(&notes)
            && normalized(&text) != normalized(release["body"].as_str().unwrap_or_default())
        {
            github.run(&strings(&["release", "edit", &tag, "--notes-file", &notes_path]))?;
            println!("{tag} 릴리스 설명을 갱신했습니다.");
        }
        println!("{tag}은 이미 게시되어 태그와 파일을 바꾸지 않았습니다.");
        return Ok(());
    }
    if existing.as_ref().is_some_and(|release| release["target_commitish"] != commit) {
        return Err("다른 커밋의 초안이 있어 변경하지 않습니다.".into());
    }
    let executable = root.join("dist").join(EXECUTABLE);
    let content = fs::read(&executable)?;
    if !content.starts_with(b"MZ") {
        return Err("올바른 Windows 실행 파일이 아닙니다.".into());
    }
    if !notes.is_file() {
        return Err(format!("릴리스 설명을 먼저 작성하세요: {notes_path}").into());
    }
    let hash = digest(&content);
    let checksum = root.join("dist").join(CHECKSUM);
    let checksum_text = format!("{hash}  {EXECUTABLE}\n");
    fs::write(&checksum, &checksum_text)?;
    if existing.is_none() {
        let title = format!("Citrus Drop {tag} (Pre-release)");
        github.run(&strings(&[
            "release",
            "create",
            &tag,
            "--target",
            commit,
            "--title",
            &title,
            "--notes-file",
            &notes_path,
            "--draft",
            "--prerelease",
            "--latest=false",
        ]))?;
    }
    let (executable, checksum) = (executable.to_string_lossy(), checksum.to_string_lossy());
    github.run(&strings(&["release", "upload", &tag, &executable, &checksum, "--clobber"]))?;

    let draft = github.release(&tag)?.ok_or("준비한 초안을 찾을 수 없습니다.")?;
    if draft["draft"] != true || draft["prerelease"] != true {
        return Err("준비한 릴리스가 프리릴리즈 초안이 아닙니다.".into());
    }
    let assets = draft["assets"].as_array().ok_or("assets")?;
    if assets.len() != 2 {
        return Err("릴리스 파일 목록이 준비한 파일과 다릅니다.".into());
    }
    for (name, expected) in [(EXECUTABLE, content.len()), (CHECKSUM, checksum_text.len())] {
        let asset = assets.iter().find(|asset| asset["name"] == name).ok_or("릴리스 파일이 빠졌습니다.")?;
        if asset["state"] != "uploaded" || asset["size"] != expected {
            return Err(format!("업로드가 완료되지 않았습니다: {name}").into());
        }
        if name == EXECUTABLE && asset["digest"] != format!("sha256:{hash}") {
            return Err("업로드한 EXE의 SHA-256 digest가 검증한 빌드와 다릅니다.".into());
        }
    }
    github.run(&strings(&["release", "edit", &tag, "--draft=false", "--prerelease", "--latest=false"]))?;
    let published = github.release(&tag)?.ok_or("게시한 릴리스를 찾을 수 없습니다.")?;
    if published["draft"] != false || published["prerelease"] != true {
        return Err("프리릴리즈로 게시되지 않았습니다.".into());
    }
    println!("{}", published["html_url"].as_str().unwrap_or_default());
    Ok(())
}

pub fn run(root: &Path) -> Result<()> {
    let manifest = fs::read_to_string(root.join("Cargo.toml"))?;
    let version = manifest.lines().find_map(|line| line.strip_prefix("version = \"")?.strip_suffix('"')).ok_or("version")?;
    let mut github = Gh { repository: std::env::var("GITHUB_REPOSITORY")? };
    publish(root, version, &std::env::var("GITHUB_SHA")?, &mut github)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct Fake {
        responses: VecDeque<Option<Value>>,
        calls: Vec<String>,
    }

    impl GitHub for Fake {
        fn release(&mut self, _: &str) -> Result<Option<Value>> {
            self.responses.pop_front().ok_or_else(|| "권한 오류".into())
        }
        fn run(&mut self, arguments: &[String]) -> Result<()> {
            self.calls.push(arguments.join(" "));
            Ok(())
        }
    }

    const CONTENT: &[u8] = b"MZverified-test-build";

    fn project(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("citrus-xtask-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("dist")).unwrap();
        fs::create_dir_all(root.join("docs/releases")).unwrap();
        fs::write(root.join("dist").join(EXECUTABLE), CONTENT).unwrap();
        fs::write(root.join("docs/releases/v1.2.3.md"), "Pre-release\n").unwrap();
        root
    }

    fn attempt(name: &str, responses: Vec<Option<Value>>, prepare: impl Fn(&Path)) -> (Result<()>, Vec<String>) {
        let root = project(name);
        prepare(&root);
        let mut github = Fake { responses: responses.into(), calls: Vec::new() };
        let result = publish(&root, "1.2.3", "commit", &mut github);
        fs::remove_dir_all(root).unwrap();
        (result, github.calls)
    }

    fn draft(hash: &str) -> Value {
        json!({"draft": true, "prerelease": true, "assets": [
            {"name": EXECUTABLE, "state": "uploaded", "size": CONTENT.len(), "digest": format!("sha256:{hash}")},
            {"name": CHECKSUM, "state": "uploaded", "size": 64 + 2 + EXECUTABLE.len() + 1},
        ]})
    }

    #[test]
    fn published_release_is_left_alone() {
        let (result, calls) = attempt("same", vec![Some(json!({"draft": false, "body": "Pre-release"}))], |_| {});
        assert!(result.is_ok() && calls.is_empty());
    }

    #[test]
    fn only_changed_or_missing_notes_are_updated_without_a_build() {
        for body in [json!("Old"), Value::Null] {
            let (result, calls) = attempt("notes", vec![Some(json!({"draft": false, "body": body}))], |root| {
                fs::remove_file(root.join("dist").join(EXECUTABLE)).unwrap();
            });
            assert!(result.is_ok());
            assert!(calls.len() == 1 && calls[0].starts_with("release edit v1.2.3 --notes-file"));
        }
    }

    #[test]
    fn invalid_executable_foreign_draft_and_api_error_stop_early() {
        let (result, calls) = attempt("invalid", vec![None], |root| {
            fs::write(root.join("dist").join(EXECUTABLE), "invalid").unwrap();
        });
        assert!(result.is_err() && calls.is_empty());
        let (result, calls) = attempt("foreign", vec![Some(json!({"draft": true, "target_commitish": "other"}))], |_| {});
        assert!(result.is_err() && calls.is_empty());
        let (result, calls) = attempt("denied", vec![], |_| {});
        assert!(result.is_err() && calls.is_empty());
    }

    #[test]
    fn publishes_only_when_the_uploaded_digest_matches() {
        let published = json!({"draft": false, "prerelease": true, "html_url": "url"});
        let good = vec![None, Some(draft(&digest(CONTENT))), Some(published)];
        let (result, calls) = attempt("good", good, |_| {});
        assert!(result.is_ok(), "{result:?}");
        assert!(calls.last().unwrap().contains("--draft=false --prerelease"));
        let (result, calls) = attempt("bad", vec![None, Some(draft("wrong"))], |_| {});
        assert!(result.unwrap_err().to_string().contains("digest"));
        assert!(!calls.iter().any(|call| call.starts_with("release edit")));
    }
}
