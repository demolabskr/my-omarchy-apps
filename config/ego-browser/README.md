# Ego Lite 포인터 설정

Ego Lite 리눅스 포트와 Omarchy 공용 에이전트 지침을 사용한다. 저장소 루트에서 `install -Dm644 config/ego-browser/SKILL.md ~/.agents/skills/ego-browser/SKILL.md`를 실행한다. Claude Code에서 사용하려면 해당 스킬 디렉터리를 `~/.claude/skills/ego-browser`에도 연결한다. [공용 지침 조각](AGENTS.md)을 `~/.agents/AGENTS.md`에 추가한다.

새 Codex 또는 Claude Code 세션에서 Ego Lite 탭 작업을 요청해 스킬이 적용되는지 확인한다. 이 설정은 에이전트가 선택할 입력 방식을 지정한다. 직접 실행하는 CLI 스크립트의 동작은 그 스크립트에 달려 있다.
