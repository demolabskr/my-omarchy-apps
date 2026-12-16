//! 문서 파일 입출력과 Markdown 해석 (UI 와 무관한 순수 로직).

use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use nsh_base::text_view::{Block, Document, MarkdownOptions, Parser};

pub const MAX_BYTES: u64 = 30 * 1024 * 1024;
pub const MD_EXTS: [&str; 6] = ["md", "markdown", "mdown", "mkd", "mkdn", "mdwn"];

pub fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| MD_EXTS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// 파일의 문자 인코딩. 저장할 때 읽을 때의 인코딩을 그대로 쓴다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enc {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    EucKr,
}

impl Enc {
    pub fn label(self) -> &'static str {
        match self {
            Enc::Utf8 => "UTF-8",
            Enc::Utf8Bom => "UTF-8 (BOM)",
            Enc::Utf16Le => "UTF-16 LE",
            Enc::Utf16Be => "UTF-16 BE",
            Enc::EucKr => "EUC-KR",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eol {
    Lf,
    Crlf,
}

impl Eol {
    fn as_str(self) -> &'static str {
        match self {
            Eol::Lf => "\n",
            Eol::Crlf => "\r\n",
        }
    }
}

/// 디스크 파일의 변경 여부를 알아보는 표식 (수정 시각 + 크기).
pub type Sig = (u128, u64);

pub fn signature(path: &Path) -> Option<Sig> {
    let meta = fs::metadata(path).ok()?;
    let ms = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis();
    Some((ms, meta.len()))
}

pub struct RawDoc {
    /// 줄바꿈을 `\n` 으로 통일한 본문.
    pub text: String,
    pub enc: Enc,
    pub eol: Eol,
    pub sig: Sig,
}

pub fn decode(buf: &[u8]) -> (String, Enc) {
    if let Some(rest) = buf.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return (String::from_utf8_lossy(rest).into_owned(), Enc::Utf8Bom);
    }
    if let Some(rest) = buf.strip_prefix(&[0xff, 0xfe]) {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return (String::from_utf16_lossy(&units), Enc::Utf16Le);
    }
    if let Some(rest) = buf.strip_prefix(&[0xfe, 0xff]) {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return (String::from_utf16_lossy(&units), Enc::Utf16Be);
    }
    match std::str::from_utf8(buf) {
        Ok(s) => (s.to_owned(), Enc::Utf8),
        Err(_) => {
            let (s, _, _) = encoding_rs::EUC_KR.decode(buf);
            (s.into_owned(), Enc::EucKr)
        }
    }
}

pub fn encode(text: &str, enc: Enc) -> Vec<u8> {
    match enc {
        Enc::Utf8 | Enc::EucKr => text.as_bytes().to_vec(),
        Enc::Utf8Bom => [&[0xef, 0xbb, 0xbf][..], text.as_bytes()].concat(),
        Enc::Utf16Le => [0xff, 0xfe]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect(),
        Enc::Utf16Be => [0xfe, 0xff]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_be_bytes))
            .collect(),
    }
}

pub fn detect_eol(text: &str) -> Eol {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    if crlf > lf { Eol::Crlf } else { Eol::Lf }
}

fn normalize_newlines(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_owned();
    }
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub fn read_doc(path: &Path) -> Result<RawDoc, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("파일이 아니에요.".into());
    }
    if meta.len() > MAX_BYTES {
        return Err("파일이 너무 커요 (30MB 초과).".into());
    }
    let buf = fs::read(path).map_err(|e| e.to_string())?;
    let utf16 = buf.starts_with(&[0xff, 0xfe]) || buf.starts_with(&[0xfe, 0xff]);
    if !utf16 && buf.iter().take(8000).any(|&b| b == 0) {
        return Err("텍스트 파일이 아닌 것 같아요.".into());
    }
    let sig = signature(path).ok_or("파일 정보를 읽을 수 없어요.")?;
    let (raw, enc) = decode(&buf);
    Ok(RawDoc {
        eol: detect_eol(&raw),
        text: normalize_newlines(&raw),
        enc,
        sig,
    })
}

/// 임시 파일에 쓴 뒤 이름을 바꿔 교체한다 (저장 도중 문제가 생겨도 원본이 깨지지 않게).
/// 실패하면 직접 덮어쓴다.
pub fn write_safely(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.ommv-{}.tmp", std::process::id()));
    let staged = fs::write(&tmp, bytes).and_then(|_| fs::rename(&tmp, path));
    if staged.is_err() {
        let _ = fs::remove_file(&tmp);
        fs::write(path, bytes)?;
    }
    Ok(())
}

/// 편집한 본문(`\n` 통일)을 읽을 때의 줄바꿈·인코딩으로 파일에 쓴다.
pub fn save_doc(path: &Path, text: &str, enc: Enc, eol: Eol) -> std::io::Result<Sig> {
    let out = match eol {
        Eol::Lf => text.to_owned(),
        Eol::Crlf => text.replace('\n', eol.as_str()),
    };
    write_safely(path, &encode(&out, enc))?;
    signature(path).ok_or_else(|| std::io::Error::other("저장 후 파일 정보를 읽지 못했어요"))
}

/// 절대 경로로 만든다 (`\\?\` 접두어와 `.` / `..` 정리).
pub fn absolute(path: &Path) -> PathBuf {
    let p = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    fs::canonicalize(&p)
        .map(|c| {
            if cfg!(windows) {
                let s = c.to_string_lossy();
                s.strip_prefix(r"\\?\").map(PathBuf::from).unwrap_or(c)
            } else {
                c
            }
        })
        .unwrap_or(p)
}

pub fn same_file(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    } else {
        a == b
    }
}

/* ───────────────────────── 문서 해석 ───────────────────────── */

pub struct Heading {
    pub level: u8,
    pub title: String,
    pub anchor: String,
    /// 이 제목으로 시작하는 조각의 번호.
    pub chunk: usize,
}

/// 해석한 문서. 제목마다 조각으로 나눠 두어 목차 이동·긴 문서 처리를 쉽게 한다.
pub struct Parsed {
    pub chunks: Vec<Document>,
    pub headings: Vec<Heading>,
}

pub fn markdown_options() -> MarkdownOptions {
    MarkdownOptions {
        frontmatter: true,
        ..Default::default()
    }
}

pub fn parse(text: &str, dir: &Path) -> Parsed {
    let text = keep_single_tildes(text);
    let mut doc = Parser::new().options(markdown_options()).markdown(&text);
    rewrite_images(&mut doc, dir);

    let Document {
        blocks, footnotes, ..
    } = doc;
    let mut chunks: Vec<Vec<Block>> = vec![Vec::new()];
    let mut headings = Vec::new();
    for block in blocks {
        if let Block::Heading { level, anchor, .. } = &block {
            if !chunks.last().is_some_and(Vec::is_empty) || !headings.is_empty() {
                chunks.push(Vec::new());
            }
            let title = plain(&block);
            headings.push(Heading {
                level: *level,
                anchor: anchor.clone().unwrap_or_default(),
                title,
                chunk: chunks.len() - 1,
            });
        }
        chunks.last_mut().expect("at least one chunk").push(block);
    }
    let last = chunks.len() - 1;
    let chunks = chunks
        .into_iter()
        .enumerate()
        .map(|(i, blocks)| {
            let mut d = Document::new(blocks);
            if i == last {
                d.footnotes = footnotes.clone();
            }
            d
        })
        .collect();
    Parsed { chunks, headings }
}

fn plain(block: &Block) -> String {
    nsh_base::TextView::plain_text(Document::new(vec![block.clone()]))
        .trim()
        .to_owned()
}

/// 취소선은 `~~두 개~~` 만 인정한다. NSH 의 해석기는 `~하나~` 도 취소선으로 보는데, 우리말 글에서는 `1~2일 · 3~5일` 처럼
/// 범위를 나타내는 물결표가 흔해서 숫자 사이가 지워진 것처럼 보였다. 같은 해석기로 물결표 하나짜리 취소선의 자리를 찾아
/// 그 물결표만 `\~` 로 바꾼다 (코드·주소·수식 안의 물결표는 취소선이 아니므로 건드리지 않는다).
pub(crate) fn keep_single_tildes(text: &str) -> std::borrow::Cow<'_, str> {
    let mut out = std::borrow::Cow::Borrowed(text);
    if !text.contains('~') {
        return out;
    }
    let mut options = markdown::ParseOptions::gfm();
    options.constructs.math_flow = true;
    options.constructs.math_text = true;
    options.constructs.frontmatter = true;
    // 하나를 풀면 남은 물결표끼리 새로 짝이 될 수 있어서, 없어질 때까지 되풀이한다
    for _ in 0..8 {
        let Ok(tree) = markdown::to_mdast(&out, &options) else {
            break;
        };
        let mut marks = Vec::new();
        single_tilde_marks(&tree, &out, &mut marks);
        if marks.is_empty() {
            break;
        }
        marks.sort_unstable();
        marks.dedup();
        let mut fixed = out.into_owned();
        for &at in marks.iter().rev() {
            fixed.insert(at, '\\');
        }
        out = std::borrow::Cow::Owned(fixed);
    }
    out
}

/// 물결표 하나로 열고 닫은 취소선의 여는·닫는 물결표 위치.
fn single_tilde_marks(node: &markdown::mdast::Node, text: &str, marks: &mut Vec<usize>) {
    if let markdown::mdast::Node::Delete(delete) = node {
        if let Some(p) = &delete.position {
            let (start, end) = (p.start.offset, p.end.offset);
            let source = text.get(start..end).unwrap_or("");
            if source.starts_with('~') && !source.starts_with("~~") && source.ends_with('~') {
                marks.push(start);
                marks.push(end - 1);
            }
        }
    }
    for child in node.children().into_iter().flatten() {
        single_tilde_marks(child, text, marks);
    }
}

/// 이미지 경로를 문서 폴더 기준 절대 경로로 바꾸고 Mermaid 코드 블록을 별도 노드로 바꾼다. 네트워크(UNC) 경로는 막는다
/// (Windows 가 로그인 정보(NTLM)를 서버로 보낼 수 있다).
fn rewrite_images(doc: &mut Document, dir: &Path) {
    let Ok(mut value) = serde_json::to_value(&*doc) else {
        return;
    };
    fix_images(&mut value, dir);
    if let Ok(fixed) = serde_json::from_value(value) {
        *doc = fixed;
    }
}

fn fix_images(v: &mut serde_json::Value, dir: &Path) {
    match v {
        serde_json::Value::Object(map) => {
            if map.get("type").and_then(|t| t.as_str()) == Some("codeBlock")
                && map
                    .get("language")
                    .and_then(|l| l.as_str())
                    .is_some_and(|l| l.eq_ignore_ascii_case("mermaid"))
            {
                let code = map
                    .get("code")
                    .and_then(|c| c.as_str())
                    .unwrap_or("")
                    .to_owned();
                map.clear();
                map.insert("type".into(), "custom".into());
                map.insert("name".into(), "mermaid".into());
                map.insert("text".into(), code.into());
                return;
            }
            if map.get("type").and_then(|t| t.as_str()) == Some("image") {
                if let Some(src) = map.get("src").and_then(|s| s.as_str()) {
                    let fixed = resolve_asset(src, dir);
                    map.insert("src".into(), fixed.into());
                }
            }
            map.values_mut().for_each(|c| fix_images(c, dir));
            // 표는 화면 너비에 맞춰 직접 그린다 (table.rs). 안의 이미지를 고친 뒤에 감싼다
            if map.get("type").and_then(|t| t.as_str()) == Some("table") {
                let mut words = String::new();
                collect_text(v, &mut words);
                let table = v.take();
                *v = serde_json::json!({ "type": "custom", "name": "table", "text": words, "data": table });
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(|c| fix_images(c, dir)),
        _ => {}
    }
}

/// 노드 안의 글자들을 모은다 (본문 찾기에 쓴다).
fn collect_text(v: &serde_json::Value, out: &mut String) {
    match v {
        serde_json::Value::Object(map) => {
            if let Some(t) = map.get("text").and_then(|t| t.as_str()) {
                out.push_str(t);
                out.push(' ');
            }
            map.values().for_each(|c| collect_text(c, out));
        }
        serde_json::Value::Array(items) => items.iter().for_each(|c| collect_text(c, out)),
        _ => {}
    }
}

fn resolve_asset(src: &str, dir: &Path) -> String {
    let lower = src.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("data:") {
        return src.to_owned();
    }
    if is_unc(src) || is_unc(&percent_decode(src)) {
        return String::new();
    }
    let path = if lower.starts_with("file:") {
        match file_url_to_path(src) {
            Some(p) => p,
            None => return String::new(),
        }
    } else if has_scheme(src) && !is_drive(src) {
        return String::new();
    } else {
        let decoded = percent_decode(src.split(['?', '#']).next().unwrap_or(src));
        let p = local_path(decoded);
        if p.is_absolute() { p } else { dir.join(p) }
    };
    path.to_string_lossy().into_owned()
}

fn local_path(decoded: String) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(decoded.replace('/', "\\"))
    } else {
        PathBuf::from(decoded)
    }
}

fn is_drive(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

fn has_scheme(s: &str) -> bool {
    match s.find(':') {
        Some(i) if i > 1 => s[..i]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)),
        _ => false,
    }
}

pub fn is_unc(s: &str) -> bool {
    s.starts_with("\\\\") || s.starts_with("//")
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok();
            if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `file:///C:/a%20b.md` → `C:\a b.md`. 네트워크 호스트가 있는 주소는 거부한다.
pub fn file_url_to_path(url: &str) -> Option<PathBuf> {
    let rest = url.get(5..)?; // "file:"
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let path = match rest.strip_prefix("//") {
        Some(after) => {
            let (host, path) = after.split_once('/').map_or((after, ""), |(h, p)| (h, p));
            if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
                return None;
            }
            format!("/{path}")
        }
        None => rest.to_owned(),
    };
    let decoded = percent_decode(&path);
    if is_unc(&decoded) {
        return None;
    }
    if cfg!(windows) {
        Some(local_path(decoded.trim_start_matches('/').to_owned()))
    } else {
        let path = PathBuf::from(decoded);
        path.is_absolute().then_some(path)
    }
}

/* ───────────────────────── 링크 ───────────────────────── */

#[derive(Debug, PartialEq)]
pub enum Link {
    /// 브라우저로 열 주소 (`http`, `https`, `mailto`, `tel`).
    External(String),
    /// 현재 문서 안의 위치.
    Anchor(String),
    /// 다른 Markdown 파일 (선택적으로 문서 안 위치까지).
    File {
        path: PathBuf,
        anchor: Option<String>,
    },
    Ignore,
}

pub fn classify_link(href: &str, current: Option<&Path>) -> Link {
    let href = href.trim();
    if href.is_empty() || href.len() > 4096 {
        return Link::Ignore;
    }
    let lower = href.to_ascii_lowercase();
    if ["http:", "https:", "mailto:", "tel:"]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        return Link::External(href.to_owned());
    }
    let (body, anchor) = match href.split_once('#') {
        Some((b, a)) => (b, Some(percent_decode(a))),
        None => (href, None),
    };
    let body = body.split('?').next().unwrap_or(body);
    if body.is_empty() {
        return anchor.map_or(Link::Ignore, Link::Anchor);
    }
    let path = if lower.starts_with("file:") {
        match file_url_to_path(body) {
            Some(p) => p,
            None => return Link::Ignore,
        }
    } else if has_scheme(body) && !is_drive(body) {
        return Link::Ignore; // javascript:, data: 등
    } else {
        let decoded = percent_decode(body);
        if is_unc(&decoded) {
            return Link::Ignore; // 네트워크(UNC) 경로는 접근하지 않는다
        }
        let p = local_path(decoded);
        match (p.is_absolute(), current.and_then(Path::parent)) {
            (true, _) => p,
            (false, Some(dir)) => dir.join(p),
            (false, None) => return Link::Ignore,
        }
    };
    if !is_markdown(&path) {
        return Link::Ignore; // Markdown 파일만 연다
    }
    Link::File { path, anchor }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_and_encodes_round_trip() {
        for enc in [Enc::Utf8, Enc::Utf8Bom, Enc::Utf16Le, Enc::Utf16Be] {
            let bytes = encode("한글 abc\n", enc);
            let (text, found) = decode(&bytes);
            assert_eq!((text.as_str(), found), ("한글 abc\n", enc));
        }
    }

    #[test]
    fn falls_back_to_euc_kr() {
        let (bytes, _, _) = encoding_rs::EUC_KR.encode("안녕하세요");
        let (text, enc) = decode(&bytes);
        assert_eq!((text.as_str(), enc), ("안녕하세요", Enc::EucKr));
    }

    #[test]
    fn detects_eol() {
        assert_eq!(detect_eol("a\r\nb\r\nc\n"), Eol::Crlf);
        assert_eq!(detect_eol("a\nb\r\nc\n"), Eol::Lf);
    }

    #[test]
    fn splits_into_chunks_at_headings() {
        let p = parse(
            "intro\n\n# A\n\ntext\n\n```\n# not a heading\n```\n\n## B\n\nx",
            Path::new("C:\\d"),
        );
        assert_eq!(p.headings.len(), 2);
        assert_eq!(p.chunks.len(), 3);
        assert_eq!((p.headings[0].chunk, p.headings[1].chunk), (1, 2));
        assert_eq!(p.headings[0].title, "A");
        assert_eq!(p.headings[1].anchor, "b");
    }

    #[test]
    fn heading_first_has_no_empty_preamble() {
        let p = parse("# A\n\nx\n\n# B", Path::new("C:\\d"));
        assert_eq!(p.chunks.len(), 2);
        assert_eq!(p.headings[0].chunk, 0);
    }

    #[test]
    fn only_double_tildes_strike_through() {
        let struck = |md: &str| {
            let p = parse(md, Path::new("C:\\d"));
            serde_json::to_string(&p.chunks)
                .unwrap()
                .contains("\"strikethrough\"")
        };
        let ranges = "S: 1~2일 · M: 3~5일 · L: 1~2주, 01~10";
        assert!(!struck(ranges));
        let p = parse(ranges, Path::new("C:\\d"));
        assert_eq!(p.chunks[0].plain_text(), ranges);
        assert!(!struck("| a | b |\n|---|---|\n| 1~2 | 3~4 |"));
        assert!(!struck("~하나~"));
        assert!(struck("~~지움~~"));
        assert!(struck("1~2일 그리고 ~~지움~~ 3~5일"));
        // 코드와 주소의 물결표는 그대로
        let code = "`a~b~c`\n\n```\nx ~y~ z\n```\n\nhttps://x.dev/~me/a~b";
        assert_eq!(keep_single_tildes(code), code);
    }

    #[cfg(windows)]
    #[test]
    fn classifies_links() {
        let cur = Path::new("C:\\docs\\a.md");
        assert_eq!(
            classify_link("https://x.dev", Some(cur)),
            Link::External("https://x.dev".into())
        );
        assert_eq!(classify_link("#sec", Some(cur)), Link::Anchor("sec".into()));
        assert_eq!(
            classify_link("sub/b.md#top", Some(cur)),
            Link::File {
                path: PathBuf::from("C:\\docs\\sub\\b.md"),
                anchor: Some("top".into())
            }
        );
        assert_eq!(
            classify_link("\\\\server\\share\\x.md", Some(cur)),
            Link::Ignore
        );
        assert_eq!(
            classify_link("//server/share/x.md", Some(cur)),
            Link::Ignore
        );
        assert_eq!(
            classify_link("file://server/share/x.md", Some(cur)),
            Link::Ignore
        );
        assert_eq!(
            classify_link("javascript:alert(1)", Some(cur)),
            Link::Ignore
        );
        assert_eq!(classify_link("notes.txt", Some(cur)), Link::Ignore);
    }

    #[cfg(windows)]
    #[test]
    fn resolves_image_paths() {
        let dir = Path::new("C:\\docs");
        assert_eq!(
            resolve_asset("img/a%20b.png", dir),
            "C:\\docs\\img\\a b.png"
        );
        assert_eq!(resolve_asset("D:/x/y.png", dir), "D:\\x\\y.png");
        assert_eq!(resolve_asset("//evil/share/a.png", dir), "");
        assert_eq!(resolve_asset("https://a/b.png", dir), "https://a/b.png");
        assert_eq!(resolve_asset("file:///C:/a%20b.png", dir), "C:\\a b.png");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn resolves_linux_markdown_and_images() {
        let current = Path::new("/docs/a.md");
        let dir = current.parent().unwrap();
        assert_eq!(
            classify_link("sub/b.md#top", Some(current)),
            Link::File {
                path: PathBuf::from("/docs/sub/b.md"),
                anchor: Some("top".into())
            }
        );
        assert_eq!(
            classify_link("file:///docs/a%20b.md", Some(current)),
            Link::File {
                path: PathBuf::from("/docs/a b.md"),
                anchor: None
            }
        );
        assert_eq!(
            classify_link("file://server/share/a.md", Some(current)),
            Link::Ignore
        );
        assert_eq!(resolve_asset("img/a%20b.png", dir), "/docs/img/a b.png");
        assert_eq!(resolve_asset("%2f%2fserver/share/a.png", dir), "");
    }
}
