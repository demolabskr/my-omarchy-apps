# 기본 독에서 Telegram 고정 유지

Omarchy의 기본 독과 `telegram-desktop` 패키지가 필요합니다. 독이 순서를 저장할 때 `org.telegram.desktop`에서 확장자를 한 번 더 제거하면 `org.telegram`이 남습니다. 이 이름을 처리하는 사용자 실행기를 추가합니다. 앱 목록에는 원래 Telegram만 표시됩니다.

저장소 루트에서 실행합니다. 기존 사용자 실행기가 있으면 내용을 확인하고 백업합니다.

```bash
install -Dm644 config/telegram-dock/org.telegram.desktop ~/.local/share/applications/org.telegram.desktop
omarchy dock pinned | grep -Eq '^org\.telegram(\.desktop){0,2}$' || omarchy dock pin org.telegram
```

독에서 Telegram을 원하는 위치로 옮긴 다음 마우스를 독 밖으로 뺐다가 다시 올립니다. 원래 위치에 Telegram이 보이고 `omarchy dock pinned`에 Telegram 항목이 하나인지 확인합니다.
