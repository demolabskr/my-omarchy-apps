# ShareX Canary 비교 실행

Omarchy x86-64에서 Bash와 systemd 사용자 세션을 사용합니다. [공식 릴리스](https://github.com/ShareX/ShareX-Canary/releases/tag/v0.8.0)의 linux-x64.tar.gz를 최상위 폴더 한 단계만 제거해 ~/.local/lib/sharex-canary에 풉니다. run을 app 폴더 옆에 복사하고 실행 권한을 부여합니다.

기존 ShareX 설정 폴더의 ApplicationConfig.json, HotkeysConfig.json, UploadersConfig.json을 접근 권한 700인 app/ShareX 폴더에 처음 한 번 복사합니다. 기존 앱을 종료한 뒤 아래 명령을 실행합니다.

```bash
systemd-run --user --unit=sharex-canary-test --collect "$HOME/.local/lib/sharex-canary/run" -silent
systemctl --user is-active sharex-canary-test
journalctl --user -u sharex-canary-test -n 20
```

로그에서 설정 세 개를 읽었는지 확인하고 영역 캡처 단축키를 시험합니다. 기존 버전으로 돌아가려면 다음 명령을 실행합니다.

```bash
systemctl --user stop sharex-canary-test
sharex -silent
```

## 기본 앱 전환

기존 사용자 설치의 ~/.local/bin/sharex 심볼릭 링크와 ShareX.desktop 자동 시작 항목, sxcu 및 sxie 연결이 있는 환경에서 사용합니다. desktop-file-utils가 필요합니다. 비교 실행을 확인한 뒤 이 폴더에서 bash activate를 한 번 실행합니다. 이전 실행기와 링크는 설치 폴더의 before-switch에 보관합니다. 앱 설정과 캡처가 app/ShareX에 있으므로 업데이트할 때 이 폴더를 보존합니다.

sharex --version으로 버전을 확인하고 다시 로그인한 뒤 영역 캡처를 시험합니다. 기본 앱 전환 후에는 위 비교 실행용 복귀 명령 대신 Canary를 종료하고 before-switch의 sharex 링크를 ~/.local/bin에, ShareX.desktop을 ~/.config/autostart에, 나머지 원래 desktop 파일을 ~/.local/share/applications에 복원합니다. old-launcher.desktop은 sharex.desktop의 사본입니다.

## 기존 캡처 폴더 공유

Canary를 종료하고 app/ShareX/ApplicationConfig.json을 백업합니다. UseCustomScreenshotsPath를 true로 설정하고 CustomScreenshotsPath에 기존 Screenshots 폴더의 절대 경로를 입력합니다. SaveImageSubFolderPattern을 %y-%mo로 지정하면 연월별로 저장합니다. Canary를 다시 실행하고 해당 월 폴더에 쓰기 권한이 있는지 확인합니다.

사진 폴더로 이전할 때는 두 앱을 종료하고 기존 Screenshots 폴더를 "$(xdg-user-dir PICTURES)/ShareX"로 옮깁니다. 이동 전에 대상 경로가 존재하지 않는지 확인하고 기존 경로에 새 폴더를 가리키는 심볼릭 링크를 만들어 과거 기록을 유지합니다. 두 버전의 CustomScreenshotsPath에 새 절대 경로를 입력하고 UseCustomScreenshotsPath를 true로 지정합니다.
