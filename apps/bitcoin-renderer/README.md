# 비트코인 렌더러

맥의 덱 대시보드에서 대기열에 넣은 작업을 Omarchy에서 받아 MP4로 만듭니다. Rust가 대기열 연결, 파일 동기화, 렌더 과정, 진행률, 취소, 버전별 저장과 백업을 처리합니다. 기존 덱의 슬라이드 전환, 내레이션, 자막과 엔딩 카드는 동봉한 렌더 엔진을 통해 Chromium과 FFmpeg로 합성합니다.

## 설치

Omarchy에서 Rust 1.89 이상, 시스템 Node.js 22 이상, Chromium, FFmpeg와 curl이 필요합니다. 한글 덱에는 Noto Sans CJK와 같은 한글 글꼴을 설치합니다.

```sh
cargo test --locked
cargo build --release --locked
install -Dm755 target/release/bitcoin-renderer ~/.local/bin/bitcoin-renderer
install -Dm644 share/bitcoin-renderer.desktop ~/.local/share/applications/bitcoin-renderer.desktop
install -Dm644 share/bitcoin-renderer.svg ~/.local/share/icons/hicolor/scalable/apps/bitcoin-renderer.svg
```

`~/.config/bitcoin-renderer/renderer.json`에 맥 서버의 주소를 설정합니다. `XDG_CONFIG_HOME`을 쓰는 경우 그 아래에 같은 파일을 둡니다. 신뢰하는 맥에서 제공하는 덱만 연결하세요.

```json
{
  "server": "http://mac.example.invalid:8787",
  "requireGpu": false
}
```

`saveRoot`에 절대 경로를 지정하면 기존 영상 보관 폴더를 계속 사용할 수 있습니다. 기본 저장 경로는 시스템 비디오 폴더 아래의 `비트코인/시리즈/제목.mp4`입니다. 비디오 폴더를 확인할 수 없는 환경에서는 `~/Videos`를 사용합니다. NVENC를 우선 사용하고 불가능하면 CPU로 합성합니다. GPU를 필수로 하려면 `requireGpu`를 `true`로 설정합니다. 여러 컴퓨터에서 동시에 연결할 때는 기기마다 서로 다른 `workerId`를 지정합니다.

맥 대시보드에서 **업무용 오마키**가 기존 Windows 대기열에 연결돼 있는 경우, 로컬 JSON에 `"target": "windows"`를 추가합니다. 이 값은 맥 서버의 대기열을 선택하며 앱은 Linux에서 실행됩니다. 기본값은 `"omarchy"`입니다. 같은 맥의 인사이트 영상 도구에서 **업무용 오마키로 보내기**를 누르면 이 대기열을 통해 전달됩니다. 렌더러가 MP4를 로컬에 저장하고 인사이트 영상의 내보내기 화면에도 업로드합니다.

다른 앱이 이 대기열로 보낸 일감 중 `renderTool`이 `"job"`인 일감(예: 바이블 스토리)은 동봉 엔진을 쓰지 않습니다. 일감 manifest의 파일을 모두 받은 뒤, 받은 `tools/render-deck.mjs`를 일감의 `appServer` 주소로 실행합니다. 렌더 중간물은 작업 폴더의 `decks/<덱 ID>/assets/render/`에 남습니다. 완성본은 `시리즈 제목/<downloadName>.mp4`로 저장하고, 렌더 도구가 만든 커버 이미지는 같은 이름의 `.png`로 옆에 둡니다.

## 사용

1. `bitcoin-renderer check`로 맥 연결과 Omarchy 대기열을 확인합니다.
2. 앱 런처에서 **비트코인 렌더러**를 실행하거나 `bitcoin-renderer run`을 실행합니다. 열린 터미널에서 연결, 파일 다운로드, 렌더 로그와 저장 경로를 볼 수 있습니다.
3. 맥 대시보드에서 **영상 제작**을 열어 대상에서 로컬 설정과 일치하는 대기열을 선택합니다. 덱의 개별 페이지 링크에서 시작했더라도 대기열 작업은 덱 전체를 대상으로 합니다. 빠르게 확인하려면 대시보드의 테스트 길이 옵션을 사용합니다.
4. 완료한 MP4는 시리즈별 폴더에서 확인합니다. 같은 이름의 파일이 있으면 `-v2`, `-v3`가 붙습니다. `Ctrl+C` 또는 맥 작업 화면의 취소로 실행 중인 렌더를 중단할 수 있습니다.

대기열에서 최대 한 건만 받고 종료하려면 `bitcoin-renderer once`를 사용합니다. 완성본을 맥으로 백업하려면 다음 명령을 실행합니다. 작업 ID가 있으면 마지막 인수에 넣어 해당 작업의 백업 기록과 연결할 수 있습니다.

```sh
bitcoin-renderer backup sample-deck "/path/to/video.mp4"
```

Windows판의 트레이와 영상 보관함 대신 Omarchy 앱 런처, 터미널 상태 화면, 백업 명령을 사용합니다. 다운로드한 덱, 내레이션, 캡처, 합성 중간물과 로그는 영상 저장 폴더의 `_렌더링-임시파일/<작업 ID>/`에 남습니다. 렌더러를 종료한 뒤 `_렌더링-임시파일` 폴더를 통째로 삭제할 수 있습니다. 다음 실행 때 폴더가 다시 만들어지며, 최종 MP4는 시리즈 폴더에 있습니다. Chromium의 실행용 프로필과 소켓은 리눅스 런타임 폴더에 만들고 렌더가 종료되면 정리합니다.
