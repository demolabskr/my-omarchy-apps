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
