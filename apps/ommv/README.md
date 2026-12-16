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

앱 라이선스는 [MIT](LICENSE)입니다. 번들 [Mermaid](assets/web/LICENSE.mermaid)와 [KaTeX](assets/web/LICENSE.katex)의 고지도 함께 보관합니다.
