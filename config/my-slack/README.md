# 마이슬랙 실행기

기존 `my-slack.desktop`과 `desktop-file-edit`가 필요합니다. 저장소 루트에서 실행합니다.

```sh
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
launcher="$data_dir/applications/my-slack.desktop"
test -f "$launcher" &&
  install -Dm644 config/my-slack/my-slack.svg "$data_dir/icons/hicolor/scalable/apps/my-slack.svg" &&
  desktop-file-edit --set-name=마이슬랙 --set-icon=my-slack "$launcher"
```

`desktop-file-validate "$launcher"`로 실행기 형식을 검사합니다. 앱 실행기에서 **마이슬랙**을 검색해 이름과 아이콘을 확인합니다.
