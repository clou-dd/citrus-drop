# Citrus Drop 프로젝트 인계

작성일: 2026-10-24 (한국 시간)

이 문서는 기존 개발 대화의 주요 결정과 확인된 구현 상태를 새 프로젝트 대화에서 이어가기 위한 요약입니다. 대화 원문 전체를 옮긴 자료는 아닙니다. 실제 수정 전에는 GitHub의 최신 소스와 작업 폴더 변경 사항을 먼저 확인하세요.

## 프로젝트와 현재 기준

- 이름: Citrus Drop / 저장소명: citrus-drop
- 사용자·기획·유지관리자: 경환 / GitHub clou-dd
- 공개 저장소: https://github.com/clou-dd/citrus-drop
- 현재 앱 버전: **0.3.3**, 배포 상태: **Pre-release**
- 릴리스: https://github.com/clou-dd/citrus-drop/releases/tag/v0.3.3
- 실행 파일: https://github.com/clou-dd/citrus-drop/releases/download/v0.3.3/CitrusDrop.exe
- 이 문서를 작성하며 확인한 main: `517fed87b32a4a4839211ba8679893348b592874`
- 릴리스 v0.3.3의 태그 기준 커밋: `5602289bf8c8bbcb6be14a8cb906bc97b967b584`
- 프로젝트는 초기 C#·WPF 구현에서 **Python·PySide6로 전환 완료**했습니다. 현재 Python 소스를 기준으로 작업합니다. 사용자는 Java·Python에 익숙합니다.

## 새 대화에서 지킬 작업 원칙

- 존댓말을 사용하고, 아부하는 표현은 피합니다. 답변·완료 보고 전에 실제 근거를 확인합니다.
- 변경을 제안하는 데서 멈추지 말고 요청한 구현·검증을 완료합니다. 사용자 확인이 실제로 필요하지 않은 단계에서 반복해서 허락을 묻지 않습니다.
- 저장소는 공개 상태이며, 이전 요청에서 작업 결과의 GitHub 커밋·반영 및 프리릴리즈 배포를 승인했습니다. 새 요청의 범위 안에서 진행하고, 무관한 변경은 추가하지 않습니다.
- 사용자의 미커밋 변경을 보존합니다. 재개 시 작업 폴더와 원격 main을 비교하고, 기존 작업을 덮어쓰지 않습니다.
- 파일명·사용자 코드 네이밍은 가능한 범위에서 snake_case를 선호합니다. Qt의 기존 메서드 이름은 API에 맞춥니다.
- 다음에 할 구체적인 작업은 새 사용자 요청을 따릅니다. 아래 개발 예정 항목이나 서명 검토를 임의로 시작하지 않습니다.

## 제품 방향과 현재 동작

Windows 10/11 64비트용 로컬 파일 변환 앱입니다. 파일을 마우스로 끌기 시작한 다음 **Shift를 한 번 누르면** 원형 변환 메뉴를 표시합니다. 원하는 형식에 놓으면 변환하며, 기본 창에서도 파일 선택·드롭 후 실행할 수 있습니다.

- Shift를 먼저 누르고 끌기 시작하는 순서는 지원하지 않습니다. 전역 Shift 감지는 Windows 전용입니다.
- 원본은 유지하고 원본과 같은 폴더에 결과를 만듭니다. 같은 이름이 있으면 번호를 붙여 기존 파일을 보호합니다.
- 파일을 변환 서버에 업로드하지 않고 PC에서 처리합니다.
- 작업 스레드로 일괄 변환하며 진행 상태·취소·작업 기록을 제공합니다.
- 트레이 사용 가능 시 `창 닫기`는 창만 숨깁니다. `프로그램 종료`는 실제 종료이며, 작업 중에는 취소 여부를 확인합니다.
- 트레이가 없는 환경은 창을 닫을 때 앱도 종료합니다.
- 상단의 정보 버튼은 **`앱 정보`**입니다. 예전 `정보·라이선스`는 작은 글씨에서 마지막 글자가 읽기 어렵다는 피드백으로 바꿨습니다. 버전·제작 정보·라이선스 창은 유지합니다.

## 구현 완료 기능

| 구분 | 현재 지원 |
| --- | --- |
| 이미지 | PNG/JPG/BMP/TIFF/GIF/WebP 상호 변환 |
| 이미지 → PDF | 이미지 하나 또는 여러 개를 목록 순서대로 A4 페이지에 배치 |
| PDF → 이미지 | 모든 페이지를 PNG 또는 JPG로 저장 |
| PDF → TXT | PDF 안에 들어 있는 문자 추출, OCR 제외 |
| 영상·음성 | 사용자가 연결한 FFmpeg로 MP4/WebM, MP3/WAV/FLAC/OGG 등 변환 |
| 기타 | ZIP 압축, 전체 파일 경로 복사 |

- GIF 애니메이션·다중 페이지 TIFF는 첫 프레임만 사용합니다.
- 영상·음성용 FFmpeg는 앱의 `FFmpeg 선택`에서 연결합니다. 자동 다운로드하지 않습니다.
- PDF → PNG/JPG는 현재 150 DPI입니다. JPG/WebP 품질은 90입니다.
- 폴더·외부 URL·가상 첨부 객체는 일반 파일 변환 입력으로 처리하지 않습니다.
- 이미지 자르기·PDF 편집·OCR·Word/Excel/PowerPoint 변환·HEIC/AVIF 지원은 아직 구현되지 않았습니다.

## 디자인·로고·폰트

- 기존 어두운 화면과 주황색 포인트를 유지합니다.
- 무료 폰트 **Pretendard v1.3.9**를 앱에 적용했습니다. Regular/SemiBold/Bold를 사용하며, 소스 설치·빌드 단계에서 공식 원본과 SHA-256을 확인합니다.
- 기본 크기는 본문 14px, 보조 설명 12px, 제목 28px입니다.
- 창·트레이·EXE에 프로젝트 로고를 연결했습니다. 현재 기준 파일은 `assets/citrus-drop.svg`, `assets/logo.png`, `assets/icon.ico`입니다.
- 폰트 고지는 `assets/fonts/OFL.txt`에 있습니다. 시스템 폰트 설치에 의존하지 않습니다.
- 기존 참고 앱의 이름을 README에 다시 넣지 않습니다.

## README와 사용자용 설명의 확정 원칙

**설명은 짧고 사용자 중심으로 작성합니다.** 다운로드·사용 방법·지원 기능을 앞에 두고, 구현·테스트·빌드 세부 사항은 별도 문서로 안내합니다.

- README는 약 48줄로 정리했습니다. 큰 기술 설명이나 상세 테스트 기록을 다시 붙이지 않습니다.
- **`Python 설치나 _internal 폴더는 필요하지 않습니다` 같은 문구를 README와 릴리스 안내에 다시 넣지 않습니다.** 이미 바뀐 과거 구조와 불필요한 설치·포장 방식 설명을 굳이 언급하지 않겠다는 사용자 결정입니다.
- README에서 커밋·비교 이력으로 연결하지 않습니다. 버전 안내는 간단한 변경 내용으로 정리하며 상세 기록은 `docs/CHANGELOG.md`에 둡니다.
- 현재 **Pre-release**임을 명시합니다.
- 기본 창·변환 완료 정지 캡처는 사용 안내 영상으로 대체했습니다.
- **드래그 중 Shift를 눌렀을 때 나오는 동그란 선택 메뉴 이미지는 반드시 유지합니다.**
- 원형 메뉴 이미지: `docs/screenshots/radial-menu.png`
- README의 움직이는 미리보기: `docs/demo/citrus-drop-guide.gif`
- 원본 가로 영상: `docs/demo/citrus-drop-guide.mp4` — 24초, 1920×1080, 30fps, 무음
- 영상은 PDF → JPG, PNG → PDF 사용 흐름을 보여줍니다. 실제 Qt 메뉴와 실제 변환 결과를 사용한 **Windows 스타일 합성 시연**입니다. Windows 탐색기를 직접 녹화한 것으로 주장하지 않습니다. 제작 기록은 `docs/demo/README.md`에 있습니다.
- 최신 릴리스 안내문에서도 Python 설치·과거 내부 폴더·불필요한 패키징 설명을 삭제했습니다. FFmpeg 연결과 OCR 미지원 등 실제 사용 조건은 남겼습니다.

## 배포·라이선스·Windows 경고

- Windows EXE는 PyInstaller의 단일 파일 방식으로 빌드합니다. 개발용 포장 설정은 `CitrusDrop.spec`입니다.
- GitHub Actions가 테스트·빌드·EXE 단독 실행·폰트·아이콘·PDF 변환을 확인한 후 새 버전을 Releases에 게시합니다.
- 현재 모든 새 배포는 **Pre-release**로 표시합니다. 정식 배포로 전환하려면 별도 변경이 필요합니다.
- 릴리스에는 `CitrusDrop.exe`와 `SHA256SUMS.txt`를 첨부합니다.
- 이미 공개한 버전의 태그·EXE는 덮어쓰지 않습니다. 같은 버전의 설명이 바뀌면 **릴리스 본문만** 갱신합니다.
- 프리릴리즈는 안정 버전용 `releases/latest`를 다운로드 대상으로 사용하지 않습니다. 현재 README는 버전별 다운로드·릴리스 주소를 사용합니다.
- 실제 빌드 파일에는 Windows 코드 서명이 적용되지 않았음을 2026-10-22 확인했습니다. 최신 워크플로에도 서명 단계는 없습니다.
- GitHub Releases는 배포 기능이며 Windows의 안전 인증이나 코드 서명을 대신하지 않습니다. 현재 EXE는 SmartScreen 경고가 나올 수 있습니다.
- SignPath 무료 오픈소스 서명은 논의만 했으며 신청·승인·적용하지 않았습니다. 서명을 완료했다고 말하지 않습니다. 유효한 서명도 새 파일의 SmartScreen 경고를 즉시 없앤다고 보장하지 않습니다.
- 최종 프로젝트 라이선스는 **MIT**입니다. 초기 비상업 제한 논의는 최종 결정이 아닙니다. 상업적 이용을 금지하는 문구를 복구하지 않습니다.
- `clou-dd`의 제작·유지관리와 **OpenAI Codex 활용 사실**을 명시합니다. 관련 기록은 `LICENSE`, `AUTHORS.md`, `THIRD_PARTY_NOTICES.md`에 있습니다.

## 소스와 작업 시작점

| 파일 | 담당 |
| --- | --- |
| `citrus_drop/ui.py` | 기본 창·원형 메뉴·드롭 이벤트 |
| `citrus_drop/app.py` | 트레이·입력 감지 연결·작업 스레드·종료 |
| `citrus_drop/native.py` | Windows 입력·Shift 제스처 |
| `citrus_drop/models.py` | 입력 종류·지원 작업 |
| `citrus_drop/converters.py` | 이미지·FFmpeg·ZIP |
| `citrus_drop/pdf_tools.py` | 이미지 PDF·PDF 렌더링·문자 추출 |
| `citrus_drop/jobs.py` | 일괄 변환·취소·기록 |
| `citrus_drop/storage.py` | 설정·임시 출력·충돌 방지 |
| `citrus_drop/typography.py` | 앱 내 Pretendard 로딩 |
| `.github/workflows/windows-build.yml` | Windows 빌드·검사·프리릴리즈 작업 |
| `.github/scripts/publish_prerelease.py` | 배포·해시 확인·기존 릴리스 설명 동기화 |

Python 지원 버전은 3.11~3.13이며 실제 검사에는 3.12를 사용했습니다. 의존성은 `requirements.txt`와 `requirements-dev.txt`를 기준으로 준비합니다. 주요 패키지는 PySide6 6.8.3, Pillow 12.3.0, pypdfium2 5.14.0, ReportLab 4.4.9입니다.

Windows 소스 실행은 `Setup.cmd` → `Start.cmd`, 빌드는 `build.cmd`입니다. 테스트는 `python -m pytest -q`, 앱 기본 실행·변환 검사는 `python main.py --smoke-test`입니다. 실제 실행 전 가상환경과 `tools/fetch_fonts.py`로 폰트를 준비하세요.

## 마지막 검증과 남은 확인

- 2026-10-22 최신 Windows CI: **48개 통과·1개 건너뜀**. 건너뛴 항목은 FFmpeg 미설치에 따른 선택적 실제 음성 변환 검사입니다.
- 해당 실행: https://github.com/clou-dd/citrus-drop/actions/runs/39763724841
- 배포 관련 검사 6개에 공개 파일 보호·설명만 갱신·잘못된 EXE 거부·해시 검증·게시 상태·API 오류 처리가 포함됩니다.
- `VALIDATION.md`에는 이전 실행인 47개 통과 기록도 남아 있습니다. 최신 검사 수치와 혼동하지 않습니다.
- Windows EXE의 자동 offscreen 실행 검사는 통과했지만, 실제 탐색기 드래그·트레이·다중 모니터·혼합 DPI 실기기 검사를 모두 완료했다고 말하지 않습니다.
- 최종 사용자용 README와 공개 릴리스 본문에서 불필요한 설치 문구가 제거되었음을 확인했습니다.

## 다음 개발 후보 — 아직 구현 전

1. 이미지 미리보기·영역 자르기·크기 변경·회전·뒤집기
2. 이미지 품질·해상도·저장 위치 설정
3. PDF 합치기·분할·페이지 선택·순서 변경
4. Windows 자동 실행·단축키 설정·다중 모니터/DPI 개선
5. 필요 시 Windows 코드 서명 검토

## 새 프로젝트 대화에서 사용할 시작 문장

> 첨부한 CITRUS_DROP_CONTEXT.md를 먼저 읽고 Citrus Drop 개발을 이어가 주세요. GitHub clou-dd/citrus-drop의 최신 소스를 확인하고, 현재 구현과 계획을 구분해 주세요. README는 짧고 사용자 중심으로 유지하고, 사용 안내 영상과 Shift 원형 메뉴 이미지를 보존해 주세요. 다음 작업은 제가 요청하는 내용에 맞춰 진행해 주세요.
