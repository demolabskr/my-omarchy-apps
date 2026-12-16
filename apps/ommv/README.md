# OMMV

NSH 기반 Markdown 뷰어 및 편집기입니다. 수식은 KaTeX, 다이어그램은 Mermaid로 표시합니다.

Omarchy에서 Rust, GTK 4, WebKitGTK 6.0 (`webkitgtk-6.0`), pkg-config가 필요합니다.

```sh
cargo test --locked
cargo build --release --locked
install -Dm755 target/release/ommv ~/.local/bin/ommv
install -Dm644 packaging/com.github.demolabskr.ommv.desktop ~/.local/share/applications/com.github.demolabskr.ommv.desktop
~/.local/bin/ommv sample/sample.md
```

한글 제목이 있는 문서에서 왼쪽 목차와 본문의 중첩 불릿을 열어 글자 위아래가 잘리지 않는지 확인합니다.

## PDF 내보내기

상단 **PDF** 버튼이나 `Ctrl+P`로 현재 탭의 문서를 A4 PDF로 저장합니다. 편집 중이면 현재 편집 내용이 반영됩니다. PDF는 원본 문서와 같은 폴더에 `파일명.pdf`로 저장되고, 같은 이름이 있으면 `파일명 (1).pdf`, `파일명 (2).pdf` 순서로 저장합니다.

Omarchy의 Chromium 또는 Google Chrome과 coreutils가 필요합니다. 한글, 표, 이미지, 수식, Mermaid가 포함된 문서를 두 번 이상 내보내 페이지 배치와 파일 이름을 확인합니다.

앱 라이선스는 [MIT](LICENSE)입니다. 번들 [Mermaid](assets/web/LICENSE.mermaid)와 [KaTeX](assets/web/LICENSE.katex)의 고지도 함께 보관합니다.
