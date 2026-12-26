# Citrus Drop 사용 안내 영상

- 앱 버전: v0.8.0
- 원본: [citrus-drop-guide.mp4](citrus-drop-guide.mp4), 1920×1080, 30fps, 약 24초, H.264, 오디오 없음
- README 미리보기: [citrus-drop-guide.gif](citrus-drop-guide.gif), 960×540, 10fps, 반복 재생
- 구성: PNG를 끌다가 Shift → PDF 만들기 → 결과 PDF 열기 / 기본 창에 PNG 세 개 놓기 → JPG로 변환 → 결과 확인

`SLINT_SCALE_FACTOR=1.25 cargo run --example demo`로 다시 만듭니다. FFmpeg가 필요하며, 화면이 없는 Linux에서는 `xvfb-run -a`를 앞에 붙이세요.

- 바탕 화면, 아이콘, 창 테두리와 마우스는 안내를 위해 그린 것입니다. Windows 실기기 녹화가 아닙니다.
- 감귤 메뉴와 기본 창은 앱의 화면 코드를 그대로 그린 것이고, PDF와 JPG도 앱이 실제로 변환한 결과입니다. Linux에서 만들어 파일 위치가 Linux 경로로 보입니다.
- 실제 변환은 금방 끝나므로 진행 표시는 알아볼 수 있게 늦춰 보여줍니다.
- 예시 이미지는 코드로 그린 그림입니다.
