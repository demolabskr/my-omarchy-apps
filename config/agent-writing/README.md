# 한국어 글쓰기

Omarchy의 `omarchy agent instructions`, Git, 비공개 스킬 정본에 대한 읽기 권한이 필요합니다.

1. 개인 스킬 저장소를 원하는 경로에 직접 clone합니다.
2. `mkdir -p ~/.agents/skills`를 실행하고, `ln -s /path/to/clone ~/.agents/skills/korean-writing`으로 연결합니다. Claude Code를 쓰면 `~/.claude/skills/korean-writing`도 같은 폴더에 연결합니다. 같은 이름의 기존 설치가 있다면 먼저 대상을 확인합니다.
3. `omarchy agent instructions`를 실행한 뒤 [글쓰기 규칙](AGENTS.md)을 `~/.agents/AGENTS.md`에 한 번 추가합니다.
4. `test -r ~/.agents/skills/korean-writing/SKILL.md`로 연결을 확인합니다. 새 에이전트 세션에서 짧은 한국어 초안을 요청하고 `korean-writing`을 읽는지 확인합니다.
