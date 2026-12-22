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

Omarchy 4.6.1에서 Encore 0.5.0 위젯의 `Theme.accent` 참조는 QML 오류를 일으킵니다. 해당 참조가 남아 있는 버전에서는 설치 또는 업데이트 후 사용자 플러그인에 다음 수정을 적용합니다.

```sh
sed -i 's/color: Theme\.accent/color: Commons.Color.accent/' ~/.config/omarchy/plugins/cgranier.encore/EncoreWidget.qml
omarchy plugin validate ~/.config/omarchy/plugins/cgranier.encore
omarchy agent look plugin ~/.config/omarchy/plugins/cgranier.encore
```

상단 바 왼쪽의 작업공간 표시 옆에 Encore 이름을 표시하려면 아래 설정을 적용합니다. `encore-setup`이 사용자 플러그인 파일을 갱신하므로 업데이트 후에도 필요한 경우 다시 적용합니다.

```sh
sed -i 's/^    text: "󰕮"$/    text: "󰕮 Encore"/' ~/.config/omarchy/plugins/cgranier.encore/EncoreWidget.qml
omarchy bar move cgranier.encore --section left --index 2
omarchy plugin validate ~/.config/omarchy/plugins/cgranier.encore
omarchy restart shell
```

## 확인

```sh
encore --version
systemctl --user is-enabled encore-watch.service
systemctl --user is-active encore-watch.service
encore doctor
encore list
encore restore last --dry-run
hyprctl configerrors
```

상단 바의 Encore 아이콘에서 저장된 배치를 확인하고, 우클릭하면 관리 UI가 열립니다. 브라우저 탭까지 복원하려면 사용하는 브라우저에서 이전 세션을 이어서 열도록 설정합니다. 실제 창 배치의 복원은 다음 로그인에서 확인합니다. 저장된 세션에는 로컬 창 제목과 실행 정보가 포함될 수 있으므로 `~/.local/state/encore`는 기기에서 따로 관리합니다.

업데이트는 `encore update`, 제거는 `encore-setup --uninstall` 후 `sudo pacman -R encore-session`으로 진행합니다. 제거 후 위젯을 포함한 저장된 바 구성을 다시 적용할 때는 `cgranier.encore` 항목을 제외합니다.
