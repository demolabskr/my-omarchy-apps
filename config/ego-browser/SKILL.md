---
name: ego-browser
description: Use the installed Ego Lite ego-browser CLI for browser and Space tasks without taking over the desktop pointer or window focus.
---

# Ego Lite 브라우저 작업

사용자가 열어 둔 탭을 `browser.listTabs()`로 찾고 현재 주소를 확인한다. `browser.switchTab()`은 포트가 백그라운드 탭 선택을 지원할 때 사용한다.

- 버튼과 링크는 선택자를 확인한 뒤 `page.locator(selector).evaluate(el => el.click())`으로 실행한다. 파일은 확인한 파일 입력 요소에 `setInputFiles()`로 전달한다. 입력은 브라우저 탭 내부에서 처리한다.
- 포인터 이벤트를 보내는 `locator.click()`, `page.mouse`, 좌표 클릭, 데스크톱 입력 도구, 창 활성화와 작업공간 전환을 사용하지 않는다. DOM 방식으로 처리할 수 없는 단계는 사용자에게 알려 수동으로 이어갈 수 있게 한다.
- `--open`, `--spaces`, `bringToFront`와 같이 창을 표시하거나 앞으로 가져오는 기능은 사용자가 화면을 열어 달라고 요청했을 때만 실행한다.
