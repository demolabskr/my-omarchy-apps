# PDF 파일 연결

qpdfview는 Qt 기반 PDF 뷰어로 문서 탭과 두 페이지 보기를 지원합니다.

## 설치와 적용

```bash
omarchy pkg aur add qpdfview
xdg-mime default qpdfview.desktop application/pdf
```

Dolphin을 사용하면 `kbuildsycoca6 --noincremental`로 KDE 앱 캐시를 새로 고칩니다.

## 확인

`xdg-mime query default application/pdf`가 `qpdfview.desktop`을 출력하는지 확인합니다. PDF를 열고 `Ctrl + 6`으로 두 페이지 보기를 켜거나 `Ctrl + T`로 새 문서 탭을 열 수 있습니다.
