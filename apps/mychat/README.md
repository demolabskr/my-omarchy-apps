# 마이채팅 / MyChat

Omarchy에서 Slack과 Telegram Desktop을 하나의 Wayland 창에 엽니다. 기본 배치는 Slack 2/3, 텔레그램 1/3입니다. 가운데 경계를 왼쪽 버튼으로 드래그하면 다음 실행에 비율을 복원합니다. 창을 닫거나 `Ctrl+Shift+Q`로 종료할 수 있습니다.

처음 실행하면 왼쪽에 Slack 워크스페이스 입력란이 열립니다. `my-team.slack.com` 같은 주소나 워크스페이스 이름을 입력하고 **연결**을 누르면 주소를 저장합니다. 주소를 바꾸려면 마이채팅 창을 닫고 앱 메뉴의 **Slack 워크스페이스 변경**을 선택하거나 `mychat --settings`를 실행하세요.

Slack은 마이채팅 전용 브라우저 프로필에서 열립니다. 텔레그램은 설치된 앱과 기존 계정 데이터를 사용합니다. 텔레그램이 이미 다른 창으로 열려 있으면 트레이 메뉴에서 완전히 종료한 뒤 마이채팅을 여세요.

파일 관리자에서 복사한 파일은 Slack과 텔레그램 입력칸에 붙여넣을 수 있습니다. 이 기능에는 `wl-clipboard`가 필요합니다. 바탕화면의 파일 관리자에서 마이채팅 창으로 드래그할 때는 각 앱의 파일 첨부 버튼을 사용하세요.

## 빌드 및 설치

Omarchy Wayland 세션, glibc, Sway/wlroots, GTK 4, Rust, Telegram Desktop, Chromium 계열 브라우저가 필요합니다.
한글 입력은 호스트의 Fcitx5에 중첩 Wayland 세션을 연결해 사용합니다.

```sh
cargo build --release --locked
install -Dm755 target/release/mychat ~/.local/bin/mychat
install -Dm755 target/release/libmychat_wl.so ~/.local/lib/mychat/libmychat_wl.so
install -Dm644 share/mychat.desktop ~/.local/share/applications/mychat.desktop
install -Dm644 share/mychat.svg ~/.local/share/icons/hicolor/scalable/apps/mychat.svg
omarchy dock pin mychat
```

Rust 실행 파일은 중첩 Sway 세션, 앱 실행과 배치를 관리합니다. Rust 공유 라이브러리는 바깥 창의 이름을 지정하고 드래그가 끝나는 시점에 저장을 요청합니다. 워크스페이스 주소, 분할 비율, Slack 프로필은 기본적으로 `~/.local/state/mychat/`에 저장됩니다.
