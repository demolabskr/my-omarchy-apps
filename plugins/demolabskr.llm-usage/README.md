# LLM 사용량 (`demolabskr.llm-usage`)

GPT(Codex), Claude, OpenCode의 남은 사용량을 Omarchy 상단 바에 바로 표시합니다. Windows용 [my-llm-tracker](https://github.com/demolabskr/my-llm-tracker)와 같은 방식으로 남은 양을 막대와 %로 보여 줍니다.

```
GPT ━━━ 99%   Claude ━━ 30%   OpenCode 24.2K 토큰
```

- 바에는 서비스마다 가장 적게 남은 한도 창의 남은 %가 표시됩니다. 40% 이상은 테마 강조색, 15~40%는 경고색, 15% 미만은 긴급색입니다.
- 한도 정보가 없는 서비스는 오늘 쓴 토큰 수를, 로그인이 필요한 서비스는 `로그인`을 표시합니다.
- 마우스를 올리면 서비스별 한도 창, 남은 %, 초기화까지 남은 시간이 툴팁으로 나옵니다.
- 좌클릭하면 5시간·7일·모델별 한도 창을 막대로 보여 주는 카드가 열립니다. 우클릭하면 바로 새로고침합니다.

## 동작 방식

이 위젯은 인증 정보를 직접 읽거나 네트워크에 접속하지 않습니다. Omarchy에 들어 있는 사용량 수집기 `omarchy-agent-usage-update`가 `~/.local/state/omarchy/agents/usage/`에 남기는 `codex.json`, `claude.json`, `opencode.json`을 읽어 표시합니다.

설정한 주기(기본 5분)마다 다음 명령으로 세 서비스의 한도만 새로 받아 옵니다. 모니터가 여러 대여도 명령은 하나의 바에서만 실행합니다.

```bash
omarchy-agent-usage-update --limits-only codex claude opencode
```

- GPT: Codex CLI 로그인(`~/.codex/auth.json`)으로 ChatGPT 플랜의 5시간·7일 한도를 받아 옵니다.
- Claude: Claude Code 로그인(`~/.claude/.credentials.json`)으로 5시간·7일·모델별 한도를 받아 옵니다. 로그인 파일이 없으면 `로그인`이 표시되므로 `claude auth login`을 실행합니다.

  Claude Code에 저장된 액세스 토큰은 8시간쯤 지나면 만료되고, CLI를 실행할 때만 갱신됩니다. Claude를 데스크톱 앱으로만 쓰면 토큰이 만료되어 수집기가 마지막으로 받은 한도를 계속 보여 줍니다. 위젯은 이 상태를 감지하면 아래 명령을 한 번 실행해 토큰을 갱신하고 Claude 한도를 다시 받아 옵니다. `/usage`는 로컬 명령이라 모델을 호출하지 않으며, 세션 기록도 남기지 않습니다. 실패하면 30분 뒤에 다시 시도합니다.

  ```bash
  claude -p /usage --no-session-persistence --strict-mcp-config
  ```
- OpenCode: OpenCode Go 구독이 있으면 5시간·7일·월간 한도를, 없으면 OpenCode 기록에서 집계한 오늘과 최근 7일 토큰 수를 표시합니다.

## 의존성

- Omarchy 셸(Quickshell)과 내장 Agents 플러그인의 수집기(`omarchy-agent-usage-update`, `omarchy-agent-usage-codex`, `omarchy-agent-usage-claude`, `omarchy-agent-usage-opencode`)
- 표시할 서비스의 CLI 로그인: Codex CLI, Claude Code, OpenCode

## 설치

```bash
cp -r plugins/demolabskr.llm-usage ~/.config/omarchy/plugins/
omarchy plugin validate ~/.config/omarchy/plugins/demolabskr.llm-usage
omarchy bar put demolabskr.llm-usage --before omarchy.agents
```

[RAM 위젯](../demolabskr.ram/README.md) 오른쪽에 두려면 두 위젯을 추가한 뒤 아래 명령을 실행합니다.

```bash
omarchy bar move demolabskr.llm-usage --section centerEnd --after demolabskr.ram
```

플러그인 ID 앞부분을 자신의 사용자 이름으로 바꾸려면 폴더 이름, `manifest.json`의 `id`와 `author`, `BarWidget.qml`의 `moduleName`을 함께 바꿉니다.

새로고침 주기는 바 설정의 위젯 항목에서 `refreshIntervalMin`(분, 1~120)으로 바꿉니다.

```json
{ "id": "demolabskr.llm-usage", "refreshIntervalMin": 10 }
```

## 확인

```bash
omarchy agent look plugin ~/.config/omarchy/plugins/demolabskr.llm-usage
jq '{tierLabel, limits, usageStatusText}' ~/.local/state/omarchy/agents/usage/codex.json
```

첫 명령은 현재 테마로 위젯을 그린 이미지 경로와 QML 오류를 출력합니다. 두 번째 명령으로 위젯이 읽는 GPT 한도 기록을 확인할 수 있습니다.

## 한계

- 수치는 각 서비스의 비공식 사용량 엔드포인트에서 Omarchy 수집기가 받아 온 값입니다. 서비스가 형식을 바꾸면 수집기가 갱신될 때까지 값이 비거나 이전 값으로 표시될 수 있습니다. 이전 값일 때는 바의 항목이 흐려지고 카드에 `이전 값 표시 중`이 붙습니다.
- 내장 Agents 위젯도 같은 기록을 갱신하므로, 두 위젯을 함께 두면 수집기가 더 자주 실행됩니다.
