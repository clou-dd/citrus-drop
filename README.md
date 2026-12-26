# Citrus Drop

<p align="center"><img src="assets/citrus-drop.svg" alt="Citrus Drop 로고" width="130"></p>

**파일을 끌고 Shift를 누르면, 원하는 형식으로 변환됩니다.**

> **v0.8.0 · Pre-release**: 기능을 추가하고 다듬는 개발 중 버전입니다.

**[Windows EXE 다운로드](https://github.com/clou-dd/citrus-drop/releases/download/v0.8.0/CitrusDrop.exe)** · [릴리스 안내](https://github.com/clou-dd/citrus-drop/releases/tag/v0.8.0)

Windows 10/11 64비트에서 다운로드한 `CitrusDrop.exe`를 실행하세요. 파일은 서버에 업로드하지 않고 PC에서 처리합니다.

## 사용 방법

1. 파일을 마우스로 끌기 시작합니다.
2. 끄는 도중 **Shift를 한 번** 누릅니다.
3. 감귤 모양 메뉴에서 원하는 형식 위에 놓습니다.

<a href="docs/demo/citrus-drop-guide.mp4"><img src="docs/demo/citrus-drop-guide.gif" alt="파일을 끌다가 Shift를 눌러 PDF로 만들고, 기본 창에서 이미지 세 개를 JPG로 바꾸는 사용 안내 영상" width="720"></a>

<img src="docs/screenshots/radial-menu.png" alt="드래그 중 Shift로 표시하는 감귤 모양 원형 메뉴" width="380">

원본은 유지하고 같은 폴더에 결과를 저장합니다. 저장 위치와 이미지 품질, PDF 해상도는 `설정`에서 바꿀 수 있습니다. 기본 창에도 같은 메뉴가 있어, 파일을 놓고 조각에서 형식을 고른 뒤 가운데를 눌러 변환할 수도 있습니다. 화면은 Windows의 밝은·어두운 설정을 따릅니다.

<img src="docs/screenshots/main-window.png" alt="왼쪽에 파일 목록, 오른쪽에 형식을 고르는 감귤 메뉴가 있는 기본 창" width="640">

<img src="docs/screenshots/dark-window.png" alt="변환을 마치고 결과를 보여주는 어두운 화면" width="640">

## 이미지 편집

목록의 이미지를 두 번 클릭하면 회전·뒤집기·자르기·크기 줄이기를 할 수 있습니다. 원본은 바꾸지 않고 변환할 때 적용합니다.

<img src="docs/screenshots/image-editor.png" alt="자를 영역과 크기를 고르는 이미지 편집 화면" width="640">

## 지원 기능

| 파일 | 할 수 있는 작업 |
| --- | --- |
| 이미지 | PNG·JPG·BMP·TIFF·GIF·WebP 변환, PDF 만들기, 회전·뒤집기·자르기·크기 줄이기 |
| PDF | 합치기, 분할, 페이지를 PNG·JPG로 저장, 문자만 TXT로 추출 |
| 영상·음성 | MP4·WebM, MP3·WAV·FLAC·OGG 등으로 변환 |
| 일반 파일 | ZIP 압축, 전체 경로 복사 |

- 영상·음성 변환은 `설정`에서 **FFmpeg를 별도 연결**해야 합니다.
- PDF 문자 추출은 OCR을 지원하지 않습니다. GIF·TIFF는 첫 프레임을 사용합니다.
- `창 닫기` 후에도 트레이에서 계속 실행합니다. 완전히 끝내려면 `프로그램 종료`를 누르세요.

[상세 사용 안내](docs/USAGE.md) · [변경 내역](docs/CHANGELOG.md) · [개발자 안내](docs/DEVELOPMENT.md) · [문제 제보](https://github.com/clou-dd/citrus-drop/issues)

[MIT 라이선스](LICENSE) · 제작·유지관리: [clou-dd](https://github.com/clou-dd) · 개발에 OpenAI Codex와 Claude Code 활용 · [제작 정보](AUTHORS.md) / [외부 구성요소](THIRD_PARTY_NOTICES.md)
