# TailRemote 원격 화면 연결

Omarchy x86_64의 Hyprland 세션과 Tailscale이 필요합니다. Tailscale 관리 콘솔의 **DNS**에서 MagicDNS와 HTTPS 인증서를 활성화합니다.

1. [TailRemote 공식 릴리스](https://github.com/LewisOrton/tailremote/releases/latest)에서 `tailremote-x86_64.pkg.tar.zst`와 `SHA256SUMS.txt`를 같은 폴더에 받습니다.
2. 다운로드 폴더에서 체크섬을 확인하고 설치합니다. `--noscriptlet`은 패키지의 `tailscale0` 전체 허용 방화벽 규칙을 건너뜁니다.

   ```sh
   awk '$2 == "tailremote-x86_64.pkg.tar.zst" { print }' SHA256SUMS.txt | sha256sum -c &&
     sudo pacman -U --noscriptlet tailremote-x86_64.pkg.tar.zst
   systemctl --user enable --now tailremote-host.service
   systemctl --user add-wants graphical-session.target tailremote-host.service
   ```

   Omarchy의 UWSM 세션은 `graphical-session.target`을 활성화합니다. 패키지의 기본 `hyprland-session.target`이 활성화되지 않는 경우에도 TailRemote가 그래픽 로그인 시 시작되도록 의존성을 추가합니다.

3. 앱 런처에서 **TailRemote**를 열어 QR 코드와 HTTPS 주소를 확인합니다. 스마트폰에서 같은 Tailscale 네트워크에 연결하고, 카메라로 QR 코드를 스캔하거나 브라우저에서 주소를 엽니다.

## 확인

```sh
systemctl --user is-active tailremote-host.service
systemctl --user list-dependencies graphical-session.target | grep tailremote-host.service
tailremote status
tailscale serve status
```

`tailscale serve status`에 `7443`이 `tailnet only`로 표시되는지 확인합니다. 스마트폰 브라우저에서 연결한 뒤 **Connect**를 눌러 화면과 터치 입력을 확인합니다.
