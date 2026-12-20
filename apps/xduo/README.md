# X Duo

X 계정 두 개를 좌우 패널에서 동시에 사용하는 GTK 3 및 WebKitGTK 기반 앱입니다. 패널마다 로그인 프로필을 따로 저장합니다. 필요에 따라 특정 패널을 닫거나 다시 열 수 있습니다.

메모리와 CPU 사용량을 줄이기 위해 동영상은 사용자가 직접 재생하고, 각 계정의 리소스 캐시 크기를 브라우저 기본값보다 줄였습니다. 이전 페이지 전체를 메모리에 보관하는 페이지 캐시도 비활성화했습니다. 뒤로가기를 사용하면 페이지를 다시 로드해야 할 수 있습니다.

X Chat의 브라우저 호환성 검사에 필요한 OPFS(웹사이트 전용 파일 저장소) 기능을 켰습니다. WebKitGTK 2.54.3의 Linux 백엔드에서는 비동기 파일 읽기·쓰기를 지원하지만 워커의 동기식 파일 접근은 구현되어 있지 않습니다. 해당 기능을 사용하는 서비스는 WebKitGTK 업데이트가 필요할 수 있습니다.

## 로그

`${XDG_DATA_HOME:-$HOME/.local/share}/xduo/logs/`에 실행마다 `session-*.log` 파일을 만듭니다. 앱 실행 및 종료 시각, WebKit 버전, 좌우 웹 프로세스 종료 사유, 페이지 로딩 오류 코드, GTK와 WebKit의 표준 오류 출력을 기록합니다. 앱 내부 오류 이벤트에는 방문한 주소를 기록하지 않습니다. 라이브러리가 출력하는 진단 메시지에는 주소 등의 정보가 포함될 수 있습니다. 로그는 사용자만 읽을 수 있도록 생성됩니다.

최근 로그 확인 방법은 다음과 같습니다.

```sh
ls -lt "${XDG_DATA_HOME:-$HOME/.local/share}/xduo/logs/"
```

## 빌드 및 설치

Omarchy에서 Rust, GTK 3 및 WebKitGTK 4.1 (2.54 이상)이 필요합니다.

```sh
cargo test --locked
cargo build --release --locked
install -Dm755 target/release/xduo ~/.local/lib/xduo/xduo
install -Dm755 share/xduo ~/.local/bin/xduo
install -Dm644 share/local.xduo.App.desktop ~/.local/share/applications/local.xduo.App.desktop
install -Dm644 share/local.xduo.App.svg ~/.local/share/icons/hicolor/scalable/apps/local.xduo.App.svg
```

앱 실행기에서 X Duo를 실행하고 새 세션 로그에 `X Duo started`가 기록되는지 확인합니다.
