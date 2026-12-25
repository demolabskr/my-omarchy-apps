# 독 앱 이름 표시와 Telegram 고정

Omarchy의 기본 독을 복제해 사용하는 설정입니다. 아이콘 위에 포인터를 0.3초 두면 앱 이름이 표시됩니다. Telegram 실행기 파일명은 `org.telegram.desktop.desktop`입니다. 고정 목록을 저장할 때 CLI가 확장자를 한 번 제거하므로 독에서 전체 파일명을 전달합니다. 예전에 저장한 `org.telegram`도 읽습니다.

## 적용

Lua 기반 Hyprland, Omarchy의 Quickshell 독 서비스, GNU patch와 telegram-desktop이 필요합니다. 저장소 루트에서 실행합니다. 기존 사용자 독이 있으면 해당 폴더를 백업하고 패치 적용 가능 여부를 먼저 확인합니다.

```bash
set -e
dir="$HOME/.config/omarchy/plugins/$USER.dock"
cp -p ~/.config/omarchy/shell.json ~/.config/omarchy/shell.json.bak-dock-$(date +%s)
if [ ! -d "$dir" ]; then
  omarchy plugin clone omarchy.dock
fi
patch --dry-run -d "$dir" -p1 < plugins/local.dock/dock.patch
patch -d "$dir" -p1 < plugins/local.dock/dock.patch
omarchy plugin enable "$USER.dock"
```

## 확인과 복원

독에서 Telegram 아이콘에 마우스를 올려 이름이 표시되는지 확인합니다. 다른 앱의 위치를 바꿨다가 돌려놓은 뒤 `omarchy dock pinned`에서 `org.telegram.desktop`이 한 번 나오는지 확인합니다. 기본 독으로 돌아가려면 `omarchy plugin enable omarchy.dock`을 실행합니다.

이 패치는 Omarchy 기본 독에서 파생했습니다. [Omarchy 라이선스](../LICENSE.omarchy)
