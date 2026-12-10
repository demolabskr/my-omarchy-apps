# YouTube Studio Duo

YouTube Studio 채널을 한 창의 좌우 두 패널에서 관리하는 Rust 앱입니다. 가운데 구분선을 끌어 패널 너비를 조절할 수 있습니다. 실행하면 Omarchy의 `studio-duo` 작업공간으로 이동해 좌우 패널과 채널 선택 도구를 표시합니다. 이전에 선택한 채널이 있으면 자동으로 다시 엽니다.

1. 상단 **＋** 아이콘으로 채널 등록 창을 열고 채널 이름을 입력합니다. 채널 고유 주소는 Studio의 `https://studio.youtube.com/channel/UC…` 주소나 `UC`로 시작하는 채널 ID를 사용합니다. 새 로그인 프로필의 첫 항목은 주소 없이 등록해 Studio 홈으로 열 수도 있습니다.
2. 처음 사용하는 Google 계정은 **새 Google 로그인 프로필**을 선택합니다. 같은 계정의 다른 채널은 이전에 만든 프로필을 선택한 뒤 해당 채널의 주소를 입력합니다.
3. 상단의 왼쪽 또는 오른쪽 목록에서 채널을 고르면 해당 패널이 바로 전환됩니다. 패널을 비우려면 목록에서 **채널 선택**을 고릅니다.
4. 새 프로필을 처음 사용하면 Chrome의 로그인 화면에서 직접 로그인합니다. 브라우저가 종료되면 상단의 다시 열기 아이콘으로 선택한 채널을 복원합니다.

등록 목록과 좌우 배정은 `${XDG_DATA_HOME:-$HOME/.local/share}/studio-duo/`에 저장됩니다. Chrome 또는 Chromium은 Google 로그인 프로필마다 다른 데이터 디렉터리를 사용합니다. 같은 로그인 프로필을 고른 채널의 창들은 그 프로필의 브라우저 세션을 공유합니다.

## 빌드

Omarchy에서 Rust, GTK 3, Google Chrome 또는 Chromium, Hyprland의 XWayland, Xlib, xprop, jq가 필요합니다.

```sh
cargo test --locked
cargo build --release --locked
install -Dm755 target/release/studio-duo ~/.local/bin/studio-duo
install -Dm644 share/local.studio-duo.App.desktop ~/.local/share/applications/local.studio-duo.App.desktop
```
