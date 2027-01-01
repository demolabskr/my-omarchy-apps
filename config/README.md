# Omarchy 설정 복원

[ShareX Canary 비교 실행](sharex-canary/README.md)
Desktop coding agent full-access defaults: [application and verification instructions](agent-permissions/README.md).

저장소 루트에서 작업하세요. 먼저 대상 파일을 백업하고 항목별로 적용합니다. 저장된 스크립트와 실행기는 `~/.local/bin`이 세션의 PATH에 있는 환경을 기준으로 합니다.

## Hyprland와 Omarchy 셸

[Shure MV7 한국어 음성 명령](voice/README.md)은 Alt + Space로 녹음을 시작하고 종료합니다.

1. [스크립트](scripts/) 중 필요한 파일을 `install -Dm755 config/scripts/<이름> ~/.local/bin/<이름>`으로 설치합니다.
2. [Hyprland Lua 조각](hyprland/)을 같은 이름의 `~/.config/hypr/` 파일에 합칩니다. Dolphin 단축키는 `dolphin-compact`가 필요합니다. 다운로드 폴더는 기본값이 `~/Downloads`이며 세션 환경 변수 `OMARCHY_DOWNLOADS_DIR`로 바꿀 수 있습니다.
3. 화면 녹화 메뉴의 키를 [메뉴 설정](omarchy/omarchy-menu.jsonc)에서 `~/.config/omarchy/extensions/omarchy-menu.jsonc`의 객체 안으로 병합합니다. 한국어 시계, 세계 시계, 상단 바 및 숨김 독은 [셸 설정](omarchy/shell.json)의 해당 키를 `~/.config/omarchy/shell.json`에 합칩니다. [플러그인](../plugins/README.md)을 먼저 설치하고, 독의 고정 앱 목록은 설치한 앱에 맞춥니다.
4. `hyprctl reload` 후 `hyprctl configerrors`를 확인합니다. 바와 메뉴는 저장 후 반영됩니다.

## 실행기와 로그인 후 앱 복원

- [실행기](shortcuts/)에서 필요한 `.desktop` 파일을 `~/.local/share/applications/`에 복사합니다. Chrome 실행기는 한국어 로캘 `ko_KR.UTF-8`을 사용합니다. Dolphin 실행기는 [QtEngine 설정](qtengine/dolphin.json)을 `~/.config/qtengine/dolphin.json`에 둡니다. `theme.font.size`(현재 `8`)가 Dolphin 전체 UI 글꼴 크기이며, 실행기와 [Encore 설정](encore/config.toml)을 함께 적용해야 로그인 복원에서도 같은 설정을 씁니다. 적용 여부는 `jq .theme.font.size ~/.config/qtengine/dolphin.json`과 Dolphin 프로세스의 `QTENGINE_CONFIG` 환경 변수로 확인합니다. Plasma Dolphin 사용자 서비스를 쓰는 경우 [서비스 설정](systemd/plasma-dolphin.service.d/)을 `~/.config/systemd/user/plasma-dolphin.service.d/`에 복사합니다.
- Cliamp는 `cliamp`, `tmux`, `python-dbus`, `python-gobject`가 필요합니다. 스크립트 두 개를 설치하고 [서비스 파일](systemd/cliamp-tray.service)을 `~/.config/systemd/user/`에 복사한 뒤 `systemctl --user daemon-reload`를 실행합니다. `cliamp-dock --background`로 트레이 기동을 확인합니다.
- [Encore](encore/README.md)는 창 배치와 세션을 자동 저장하고 로그인 시 복원합니다.
- Encore 또는 로그인 복원 훅이 설치되지 않은 경우 `omarchy-restore-open-apps`를 사용합니다. `omarchy-restore-open-apps`는 `python-gobject`와 Hyprland 세션이 필요합니다. `~/.local/bin/omarchy-restore-open-apps --show`로 감지되는 앱을 확인할 수 있습니다. 로그인 시 복원하려면 `autostart.lua`의 해당 줄을 적용합니다. 앱 목록은 로컬 상태 디렉터리에 기록됩니다.
- OWE 테마 연동은 OWE 데몬과 `socat`을 사용할 때 `omarchy hook install theme-set config/scripts/10-owe-sync`로 설치합니다.

## 터미널과 화면

[터미널 설정](terminal/README.md)의 글꼴 값만 사용 중인 터미널에 병합하세요. 모니터 해상도, 배율, 위치는 새 기기의 Omarchy 모니터 패널에서 선택합니다.

[SSH 접속 별칭 설정](ssh/README.md)을 참고해 서버별 주소와 계정을 로컬 SSH 설정에 추가합니다.

## TailRemote

[TailRemote 설정](tailremote/README.md)을 적용하면 같은 Tailscale 네트워크에 연결된 스마트폰의 브라우저에서 Omarchy 화면을 제어할 수 있습니다.

## 에이전트 기본 글쓰기

[한국어 글쓰기 설정](agent-writing/README.md)을 적용하면 Omarchy 에이전트가 한국어 글을 작성하거나 다듬을 때 공용 스킬을 기본으로 사용합니다.

## OpenCode

`omarchy install ai cli opencode`로 Omarchy 공식 패키지와 앱 실행기를 설치합니다. `opencode --version`으로 설치를 확인하고 앱 실행기에서 OpenCode를 열거나 터미널에서 `opencode`를 실행합니다. 공용 에이전트 지침은 설치 과정에서 연동됩니다.

## XnView MP

`omarchy pkg aur add xnviewmp`로 설치한 다음 `omarchy dock pin XnView`를 실행합니다. `omarchy dock pinned | grep -Fx XnView`로 고정을 확인하고, 독의 XnView 아이콘으로 앱을 엽니다.

기본 이미지 뷰어로 지정하려면 `xnviewmp`와 `gio`가 설치된 상태에서 `bash config/image-viewer/set-xnview-default.sh`를 실행합니다. `xdg-mime query default image/png`와 `xdg-mime query default image/webp`가 모두 `XnView.desktop`을 출력하는지 확인합니다.

## Mousepad

[TXT 파일 연결 설정](text-editor/README.md)을 적용하면 파일 관리자에서 텍스트 파일을 열 때 Mousepad가 실행됩니다.

## LibreOffice

[Office 파일 연결 설정](office-defaults/README.md)을 적용하면 XLS·XLSX는 Calc로, DOC·DOCX는 Writer로, PPT·PPTX는 Impress로 열립니다.

## PDF 뷰어

[PDF 파일 연결 설정](pdf-viewer/README.md)을 적용하면 PDF 파일이 qpdfview에서 열립니다.

## Markdown 뷰어

[Markdown 파일 연결 설정](markdown-viewer/README.md)을 적용하면 파일 관리자에서 `.md` 파일을 열 때 md-viewer가 실행됩니다.

## Zoom Workplace

`omarchy pkg aur add zoom`으로 설치합니다. AUR 패키지는 Zoom의 공식 Arch Linux 배포본을 사용하며 기존 PipeWire 구성에서 설치할 수 있습니다. `pacman -Q zoom`으로 설치를 확인하고 앱 실행기에서 Zoom Workplace를 엽니다.

앱 실행기에 기존 Zoom 웹 실행기가 우선 표시되면 `~/.local/share/applications/Zoom.desktop`의 `Exec`가 `omarchy-webapp-handler-zoom`인지 확인합니다. 해당 파일을 실행기 폴더 밖에 백업하고 `update-desktop-database ~/.local/share/applications`를 실행하면 패키지에 포함된 Zoom Workplace 실행기가 표시됩니다.

## Dolphin 압축 메뉴

`omarchy pkg add ark`로 KDE Ark를 설치하고 Dolphin을 다시 엽니다. 파일이나 폴더를 우클릭하면 압축 메뉴가, 압축 파일을 우클릭하면 압축 풀기 메뉴가 나타납니다. `pacman -Ql ark | grep fileitemaction`으로 Dolphin용 플러그인 설치를 확인할 수 있습니다.

## OBS 마이크 필터

오디오 믹서에서 녹음에 쓰는 마이크의 필터를 엽니다. 3밴드 이퀄라이저는 저음과 중음 0 dB, 고음 -1.5 dB로 설정합니다. 그 아래에 컴프레서를 두고 비율 2.5:1, 임계값 -18 dB, 어택 10 ms, 릴리스 100 ms, 출력 게인 0 dB로 설정합니다. 리미터를 사용 중이면 마지막에 둡니다. 짧게 녹음해 평소 말소리와 큰 말소리를 재생해 확인합니다.

## 마이슬랙

[마이슬랙 실행기 설정](my-slack/README.md)에서 한글 이름과 아이콘을 적용합니다.

[기본 독의 Telegram 고정](telegram-dock/README.md)은 실행기 별칭으로 독 순서를 변경해도 고정을 유지합니다.

## Ego Lite Spaces

[Ego Lite 리눅스 포트](https://github.com/invergent-ai/agenticbrowser)를 설치한 뒤 `ego-browser --install-desktop-entry`로 실행기를 등록합니다. Omarchy의 Google Chrome을 쓴다면 실행기의 `Exec=` 뒤에 `/usr/bin/env EGO_LINUX_CHROME=/opt/google/chrome/chrome `을 추가합니다. 실행기가 Omarchy의 Chrome 래퍼를 거치지 않고 전용 프로필을 시작하도록 하는 설정입니다. `gtk-launch ego-lite-linux`로 Spaces 탭을 열고 `ego-browser --doctor`에서 브라우저가 실행 중인지 확인합니다.

## WireGuard

[WireGuard 분할 라우팅 설정](wireguard/README.md)을 적용하면 VPN을 수동 연결하고 지정한 목적지의 트래픽만 VPN을 통해 전송할 수 있습니다.
