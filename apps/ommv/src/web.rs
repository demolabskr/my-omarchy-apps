//! Mermaid 다이어그램과 블록 수식을 WebView2 로 그린다.
//!
//! 번들한 Mermaid·KaTeX 를 이 PC 안에서만 열리는 작은 http 서버(127.0.0.1)로 내주고,
//! `diagram.html` 을 그 주소로 연다 (원문은 `#` 뒤에 base64 로 실어 보낸다).
//! NSH 의 WebView 는 `file:` 주소를 열 수 없어서 이렇게 한다.

use std::{
    io::{Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::OnceLock,
    time::Duration,
};

const FILES: &[(&str, &[u8])] = &[
    ("diagram.html", include_bytes!("../assets/web/diagram.html")),
    ("mermaid.min.js", include_bytes!("../assets/web/mermaid.min.js")),
    ("katex.min.js", include_bytes!("../assets/web/katex.min.js")),
    ("katex.min.css", include_bytes!("../assets/web/katex.min.css")),
    (
        "fonts/KaTeX_AMS-Regular.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_AMS-Regular.woff2"),
    ),
    (
        "fonts/KaTeX_Caligraphic-Bold.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Caligraphic-Bold.woff2"),
    ),
    (
        "fonts/KaTeX_Caligraphic-Regular.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Caligraphic-Regular.woff2"),
    ),
    (
        "fonts/KaTeX_Fraktur-Bold.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Fraktur-Bold.woff2"),
    ),
    (
        "fonts/KaTeX_Fraktur-Regular.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Fraktur-Regular.woff2"),
    ),
    (
        "fonts/KaTeX_Main-Bold.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Main-Bold.woff2"),
    ),
    (
        "fonts/KaTeX_Main-BoldItalic.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Main-BoldItalic.woff2"),
    ),
    (
        "fonts/KaTeX_Main-Italic.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Main-Italic.woff2"),
    ),
    (
        "fonts/KaTeX_Main-Regular.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Main-Regular.woff2"),
    ),
    (
        "fonts/KaTeX_Math-BoldItalic.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Math-BoldItalic.woff2"),
    ),
    (
        "fonts/KaTeX_Math-Italic.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Math-Italic.woff2"),
    ),
    (
        "fonts/KaTeX_SansSerif-Bold.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_SansSerif-Bold.woff2"),
    ),
    (
        "fonts/KaTeX_SansSerif-Italic.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_SansSerif-Italic.woff2"),
    ),
    (
        "fonts/KaTeX_SansSerif-Regular.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_SansSerif-Regular.woff2"),
    ),
    (
        "fonts/KaTeX_Script-Regular.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Script-Regular.woff2"),
    ),
    (
        "fonts/KaTeX_Size1-Regular.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Size1-Regular.woff2"),
    ),
    (
        "fonts/KaTeX_Size2-Regular.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Size2-Regular.woff2"),
    ),
    (
        "fonts/KaTeX_Size3-Regular.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Size3-Regular.woff2"),
    ),
    (
        "fonts/KaTeX_Size4-Regular.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Size4-Regular.woff2"),
    ),
    (
        "fonts/KaTeX_Typewriter-Regular.woff2",
        include_bytes!("../assets/web/fonts/KaTeX_Typewriter-Regular.woff2"),
    ),
];

static PORT: OnceLock<Option<u16>> = OnceLock::new();

#[cfg(target_os = "linux")]
pub fn write_print_assets(dir: &std::path::Path) -> std::io::Result<()> {
    for &(name, bytes) in FILES.iter().filter(|(name, _)| *name != "diagram.html") {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, bytes)?;
    }
    Ok(())
}

fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn serve(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = [0u8; 4096];
    let mut len = 0;
    while len < buf.len() {
        match stream.read(&mut buf[len..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                len += n;
                if buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
        }
    }
    let head = String::from_utf8_lossy(&buf[..len]);
    let path = head
        .lines()
        .next()
        .and_then(|l| l.strip_prefix("GET "))
        .and_then(|l| l.split(' ').next());
    let name = path.map(|p| p.split(['?', '#']).next().unwrap_or(p).trim_start_matches('/'));
    let file = name.and_then(|n| FILES.iter().find(|(f, _)| *f == n));
    match file {
        Some((name, bytes)) => {
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: max-age=86400\r\nConnection: close\r\n\r\n",
                content_type(name),
                bytes.len()
            );
            let _ = stream
                .write_all(header.as_bytes())
                .and_then(|()| stream.write_all(bytes));
        }
        None => {
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
    }
}

/// 번들한 파일을 이 PC(127.0.0.1)에서만 내주는 작은 서버를 띄우고 포트를 돌려준다.
fn start() -> Option<u16> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    std::thread::Builder::new()
        .name("ommv-web".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = std::thread::Builder::new()
                    .name("ommv-web-conn".into())
                    .spawn(move || serve(stream));
            }
        })
        .ok()?;
    Some(port)
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n =
            (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Mermaid,
    Math,
}

/// 다이어그램/수식을 보여 줄 페이지 주소.
pub fn page_url(kind: Kind, source: &str, dark: bool) -> Option<String> {
    let (fg, bg) = if dark {
        ("e6edf3", "0d1117")
    } else {
        ("1f2328", "ffffff")
    };
    let port = (*PORT.get_or_init(start))?;
    let k = match kind {
        Kind::Mermaid => "mermaid",
        Kind::Math => "math",
    };
    Some(format!(
        "http://127.0.0.1:{port}/diagram.html?k={k}&d={}&fg={fg}&bg={bg}#{}",
        u8::from(dark),
        base64(source.as_bytes())
    ))
}

#[cfg(test)]
mod tests {
    use super::base64;

    #[test]
    fn base64_matches_reference() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64("한".as_bytes()), "7ZWc");
    }
}
