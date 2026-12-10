# Filesystem searches

Google Drive is mounted through rclone at `~/Google Drive`. Recursive searches and backup operations for local files must skip this mount. Search the relevant local directory directly. If a search must span the home directory, explicitly prune the Google Drive path and use `find -xdev` to stay on the local filesystem. Access the mount when the task specifically needs Google Drive files.

# Omarchy 앱과 설정 보관

사용자가 이 컴퓨터에서 요청한 Omarchy 앱 제작·수정과 데스크톱 설정 변경은 검증 후 `demolabskr/my-omarchy-apps`에 반영하고 푸시한다. 로컬 작업 사본은 `~/Work/my-omarchy-apps`다. 앱은 `apps/<이름>/`, 플러그인은 `plugins/<ID>/`, 설정은 `config/<기능>/`에 두고 README에 의존성, 설치 또는 적용 방법, 확인 방법을 갱신한다. 기존 원격 변경사항을 확인하고 강제 푸시는 사용하지 않는다.

Git 작업에는 `demolabskr` 계정을 쓴다. 컴퓨터의 기존 Git 설정은 유지하고 이 공개 저장소에서는 GitHub noreply 이메일을 저장소 로컬 설정으로 사용한다. 커밋 전 변경 내용을 검토하여 개인 이메일, 실명, 사용자별 절대 경로, 계정·워크스페이스 식별자, 내부 호스트, 인증정보, 브라우저 프로필, 로그와 로컬 상태를 제외한다. 기기별 값은 예시 또는 환경 변수로 일반화한다. 앱은 검토한 소스와 필요한 라이선스만 복사한다. 게시할 수 없는 항목과 푸시 실패는 결과에 명시한다.
