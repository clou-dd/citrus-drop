# 개발자 안내

Citrus Drop은 Rust와 [Slint](https://slint.dev)로 만든 단일 실행 파일입니다.

## 준비와 실행

Windows 10/11 64비트에서 [Rust](https://rustup.rs) 1.95 이상과 Visual Studio Build Tools(C++ 데스크톱 개발)가 필요합니다. C 라이브러리를 따로 컴파일하지는 않습니다.

```powershell
cargo xtask fetch   # 폰트·PDFium·라이선스 전문 준비 (처음과 의존성 변경 후)
cargo run
cargo build --release   # target/release/CitrusDrop.exe
```

`cargo xtask fetch`는 Pretendard v1.3.9와 PDFium 7881을 고정된 주소에서 받아 SHA-256을 확인합니다. 실행 파일에 모두 포함하므로 앱은 실행 중에 아무것도 내려받지 않습니다.

Linux에서도 화면과 변환을 개발·테스트할 수 있습니다. 전역 Shift 메뉴, 트레이, 파일 드롭은 Windows에서만 동작합니다.

## 소스 구조

| 파일 | 담당 |
| --- | --- |
| `ui/main.slint` | 기본 창: 왼쪽의 파일과 결과, 오른쪽의 감귤 메뉴 |
| `ui/editor.slint`, `ui/sheets.slint` | 이미지 편집, 설정·정보·종료 확인 창 |
| `ui/state.slint` | Rust와 주고받는 상태와 콜백 |
| `ui/controls.slint`, `ui/theme.slint` | 버튼·칩 등 공통 요소, 밝은·어두운 화면의 색과 글자 크기 |
| `src/app.rs` | 화면·트레이·작업 스레드 연결, 종료 |
| `src/wheel.rs` | 감귤 메뉴의 판정과 그리기. 끌 때 뜨는 메뉴와 기본 창이 함께 사용 |
| `src/gesture.rs` | 드래그 중 Shift를 알아보는 상태 기계 |
| `src/platform/windows.rs` | 트레이, 원형 메뉴 창, OLE 파일 드롭, 입력 상태 |
| `src/models.rs` | 지원 형식과 메뉴 규칙 |
| `src/edit.rs` | 이미지 회전·뒤집기·자르기·크기 변경 |
| `src/options.rs` | 품질·해상도·저장 위치 |
| `src/convert.rs`, `src/pdf.rs` | 이미지·FFmpeg·ZIP, PDF 처리 |
| `src/pages.rs` | 입력한 페이지 범위 해석 |
| `src/jobs.rs` | 일괄 처리·취소·작업 기록 |
| `src/storage.rs` | 결과 이름 충돌 방지·설정·임시 파일 |
| `src/resources.rs`, `build.rs` | 실행 파일에 포함하는 PDFium·폰트·고지 |
| `xtask/` | 빌드 준비와 릴리스 게시 |

## 테스트

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo run -- --smoke-test
```

`tests/window.rs`는 실제 화면 컴포넌트를 화면 없는 테스트 백엔드에서 조작합니다. FFmpeg가 `PATH`에 없으면 실제 음성 변환 검사만 건너뜁니다. `--smoke-test`는 창·파일 드롭·PDF 변환·원형 메뉴를 확인하고 종료합니다.

README의 화면은 `cargo run --example screenshots`, 안내 영상은 `SLINT_SCALE_FACTOR=1.25 cargo run --example demo`로 다시 만듭니다. 검증 결과와 남은 실기기 항목은 [VALIDATION.md](../VALIDATION.md)에 기록합니다.

## 로고

`assets/citrus-drop.svg`가 원본입니다. 로고를 바꾸면 512px `logo.png`와 16·24·32·48·64·128·256px을 담은 `icon.ico`를 함께 내보내 교체하세요.

## 라이선스 주의

Slint는 무료 라이선스(Royalty-free 2.0)로 사용하며, 앱 정보 창의 `AboutSlint` 표시가 그 조건입니다. 삭제하지 마세요. 외부 구성요소의 라이선스 전문은 `cargo xtask fetch`가 모아 실행 파일에 넣습니다.

## 프리릴리즈 배포

1. `Cargo.toml`의 버전을 올리고 `docs/releases/v버전.md`에 안내를 작성합니다. README의 버전·링크와 변경 내역도 맞춥니다.
2. `main`에 반영하면 GitHub Actions가 Windows에서 테스트·빌드·단독 실행을 검사한 뒤 EXE와 `SHA256SUMS.txt`를 프리릴리즈로 게시합니다.

이미 게시한 버전의 태그와 EXE는 바꾸지 않습니다. 같은 버전에서 안내 문서만 바뀌면 릴리스 본문만 갱신합니다. 실패로 남은 초안은 같은 커밋에서만 이어서 게시합니다.
