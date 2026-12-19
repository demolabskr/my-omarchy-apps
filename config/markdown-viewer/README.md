# Markdown 파일 연결

[md-viewer](https://github.com/aydiler/md-viewer)를 `.md` 파일의 기본 앱으로 씁니다. egui로 그리는 Rust 앱이라 WebView 없이 GFM 표, LaTeX 수식, Mermaid 다이어그램을 표시합니다.

## 설치와 적용

AUR 패키지 `md-viewer-bin`으로 설치한 뒤 Markdown 형식을 연결합니다.

```bash
omarchy pkg aur add md-viewer-bin
xdg-mime default md-viewer.desktop text/markdown text/x-markdown
```

Dolphin을 쓰면 `kbuildsycoca6 --noincremental`로 KDE 앱 캐시를 새로 고칩니다.

## 확인

`xdg-mime query default text/markdown`이 `md-viewer.desktop`을 출력하는지 확인하고, 파일 관리자에서 `.md` 파일을 더블클릭합니다.

md-viewer는 이미 창이 떠 있어도 새로 연 파일을 새 창으로 엽니다. 긴 한국어 라벨이 있는 Mermaid 노드는 글자가 상자 밖으로 넘칠 수 있습니다.
