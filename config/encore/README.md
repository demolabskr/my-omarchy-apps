# Encore 세션 복원

[Encore](https://github.com/cgranier/encore)는 Hyprland에서 창, 워크스페이스, 모니터 배치와 지원하는 앱 세션을 저장하고 복원합니다. Hyprland 0.56 이상이 필요합니다. Omarchy 4.6.1과 Encore 0.5.0에서 설치를 확인했습니다.

## 설치

[공식 릴리스](https://github.com/cgranier/encore/releases)에서 Arch Linux x86_64 패키지와 `SHA256SUMS`를 받아 설치합니다. v0.5.0 기준 명령입니다.

```sh
curl -fLO https://github.com/cgranier/encore/releases/download/v0.5.0/encore-session-0.5.0-1-x86_64.pkg.tar.zst
curl -fLO https://github.com/cgranier/encore/releases/download/v0.5.0/SHA256SUMS
sha256sum -c SHA256SUMS && sudo pacman -U encore-session-0.5.0-1-x86_64.pkg.tar.zst
encore-setup
```

`encore-setup`이 로그인 복원 훅, 사용자 systemd 서비스, `cgranier.encore` 바 위젯, 메뉴와 전원 동작, Encore UI 창 규칙, 에이전트 스킬을 설치합니다. 기존 `omarchy-restore-open-apps`를 사용했다면 [autostart.lua](../hyprland/autostart.lua)의 조건부 실행을 적용하고 이전 감시 프로세스를 종료하거나 다음 로그인부터 설정을 적용합니다. [종료 버튼](../../plugins/demolabskr.shutdown/)을 함께 설치하면 종료 전 `encore prepare-exit`이 실행됩니다.

## Dolphin 실행기 설정 유지

로그인 복원에서도 Dolphin이 `dolphin-compact` 실행기를 거쳐 QtEngine의 [Dolphin 글꼴 설정](../qtengine/dolphin.json)을 쓰도록 합니다.

```sh
install -Dm644 config/encore/config.toml ~/.config/encore/config.toml
encore doctor
```

`encore restore last --class 'org\.kde\.dolphin' --all --dry-run`에서 실행 명령이 `dolphin-compact`인지 확인합니다. 실행 중인 Dolphin 프로세스는 `/proc/<pid>/environ`의 `QTENGINE_CONFIG`로 확인합니다.

## 상단 바 위치 유지

Encore 0.5.2의 `encore-setup`은 업데이트 시 사용자 플러그인 파일을 교체하고 위젯을 오른쪽에 배치합니다. 다음 사용자 systemd 서비스와 경로 감시 유닛을 설치하면 로그인 및 업데이트 후 왼쪽 세 번째 자리에 Encore 이름과 아이콘을 자동으로 복구합니다. Encore 0.5.0의 `Theme.accent` 호환성 오류도 함께 수정합니다. `jq`와 Omarchy CLI가 필요합니다.

```sh
install -Dm755 config/encore/encore-bar-restore ~/.local/bin/encore-bar-restore
install -Dm644 config/encore/encore-bar-restore.service ~/.config/systemd/user/encore-bar-restore.service
install -Dm644 config/encore/encore-bar-restore.path ~/.config/systemd/user/encore-bar-restore.path
systemctl --user daemon-reload
systemctl --user enable --now encore-bar-restore.path encore-bar-restore.service
```

위젯을 다른 위치로 옮기려면 먼저 `systemctl --user disable --now encore-bar-restore.path encore-bar-restore.service`를 실행합니다.

## 확인

```sh
encore --version
systemctl --user is-enabled encore-watch.service
systemctl --user is-active encore-watch.service
systemctl --user is-active encore-bar-restore.path
omarchy plugin validate ~/.config/omarchy/plugins/cgranier.encore
encore doctor
encore list
encore restore last --dry-run
hyprctl configerrors
```

상단 바의 Encore 아이콘에서 저장된 배치를 확인하고, 우클릭하면 관리 UI가 열립니다. 브라우저 탭까지 복원하려면 사용하는 브라우저에서 이전 세션을 이어서 열도록 설정합니다. 실제 창 배치의 복원은 다음 로그인에서 확인합니다. 저장된 세션에는 로컬 창 제목과 실행 정보가 포함될 수 있으므로 `~/.local/state/encore`는 기기에서 따로 관리합니다.

업데이트는 `encore update`, 제거는 `encore-setup --uninstall` 후 `sudo pacman -R encore-session`으로 진행합니다. 제거 후 위젯을 포함한 저장된 바 구성을 다시 적용할 때는 `cgranier.encore` 항목을 제외합니다.
