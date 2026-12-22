# Omarchy 상단 바 플러그인

| 폴더 | 동작 |
| --- | --- |
| `demolabskr.workspaces` | 작업공간과 알림이 있는 창 표시 |
| `demolabskr.tray` | 트레이에서 앱 아이콘 고정 및 표시 |
| `demolabskr.suspend` | 절전 버튼 |
| `demolabskr.hibernate` | 최대절전 버튼. 해당 시스템에서 최대절전이 구성되어 있어야 합니다. |
| `demolabskr.shutdown` | 종료 버튼. Encore 설치 시 종료 전에 세션을 저장합니다. |
| [`demolabskr.ram`](demolabskr.ram/README.md) | 3초마다 갱신되는 RAM 사용률 |
| [`demolabskr.llm-usage`](demolabskr.llm-usage/README.md) | GPT(Codex), Claude, OpenCode 남은 사용량을 바에 표시. 의존성과 확인 방법은 해당 README에 있습니다. |

저장소 루트에서 원하는 플러그인 폴더를 `~/.config/omarchy/plugins/`에 복사한 뒤 Omarchy 바 설정에서 해당 ID를 추가합니다. [저장된 바 레이아웃](../config/omarchy/shell.json)은 기본적으로 최대절전 위젯을 배치하지 않습니다. 작업공간과 트레이 위젯은 Omarchy 내장 플러그인에서 파생되었습니다. [Omarchy MIT 라이선스](LICENSE.omarchy)
