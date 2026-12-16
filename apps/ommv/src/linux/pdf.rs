//! Render the current Markdown preview as a paginated PDF using Chromium.

use std::{
    ffi::OsString,
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Seek},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};

use nsh_platform_linux::gtk4::gio::{self, prelude::FileExt};

struct PrintDirectory(PathBuf);

impl PrintDirectory {
    fn create() -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let dir = std::env::temp_dir().join(format!(
                "ommv-print-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match DirBuilder::new().mode(0o700).create(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
    }
}

impl Drop for PrintDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn save_unique(rendered: &Path, source: &Path) -> io::Result<PathBuf> {
    let stem = source.file_stem().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "문서의 파일 이름을 확인할 수 없어요.",
        )
    })?;
    let mut pdf = File::open(rendered)?;
    let mut header = [0; 5];
    pdf.read_exact(&mut header)?;
    if &header != b"%PDF-" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "올바른 PDF가 생성되지 않았어요.",
        ));
    }
    pdf.rewind()?;

    for index in 0u64.. {
        let mut name = OsString::from(stem);
        if index > 0 {
            name.push(format!(" ({index})"));
        }
        name.push(".pdf");
        let path = source.with_file_name(name);
        let mut output = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(output) => output,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        let result = io::copy(&mut pdf, &mut output).and_then(|_| output.sync_all());
        drop(output);
        if let Err(error) = result {
            let _ = fs::remove_file(&path);
            return Err(error);
        }
        return Ok(path);
    }
    unreachable!("an unbounded sequence of file names")
}

fn file_uri(path: &Path) -> String {
    gio::File::for_path(path)
        .uri()
        .replace('&', "&amp;")
        .replace('"', "&quot;")
}

pub fn export(source: &Path, text: &str) -> Result<PathBuf, String> {
    let browser = ["/usr/lib/chromium/chromium", "/opt/google/chrome/chrome"]
        .into_iter()
        .find(|path| Path::new(path).is_file())
        .ok_or("PDF 내보내기에 Chromium 또는 Google Chrome이 필요해요.")?;
    let preview = PrintDirectory::create().map_err(|error| error.to_string())?;
    let dir = &preview.0;
    let html = dir.join("preview.html");
    let pdf = dir.join("preview.pdf");

    let mut options = markdown::Options::gfm();
    options.parse.constructs.frontmatter = true;
    options.parse.constructs.math_text = true;
    options.parse.constructs.math_flow = true;
    let body = markdown::to_html_with_options(&crate::doc::keep_single_tildes(text), &options)
        .map_err(|error| error.to_string())?;
    let parent = source.parent().ok_or("문서 폴더를 확인할 수 없어요.")?;
    let base = file_uri(parent);
    let assets = file_uri(dir);
    let page = include_str!("../../assets/web/print.html");
    let (head, tail) = page
        .split_once("<!-- OMMV_BODY -->")
        .expect("print body marker");
    let head = head
        .replace("OMMV_BASE/", &format!("{base}/"))
        .replace("OMMV_ASSETS/", &format!("{assets}/"));
    let tail = tail.replace("OMMV_ASSETS/", &format!("{assets}/"));
    crate::web::write_print_assets(dir).map_err(|error| error.to_string())?;
    fs::write(&html, format!("{head}{body}{tail}")).map_err(|error| error.to_string())?;

    let status = Command::new("timeout")
        .args(["--kill-after=3s", "45s", browser])
        .args([
            "--headless",
            "--no-first-run",
            "--disable-extensions",
            "--disable-background-networking",
            "--allow-file-access-from-files",
            "--no-pdf-header-footer",
            "--virtual-time-budget=15000",
        ])
        .arg(format!("--user-data-dir={}", dir.join("profile").display()))
        .arg(format!("--print-to-pdf={}", pdf.display()))
        .arg(gio::File::for_path(&html).uri())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| error.to_string())?;
    if !status.success() {
        return Err(format!("브라우저에서 PDF를 만들지 못했어요 ({status})."));
    }
    save_unique(&pdf, source).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_pdf_without_overwriting_existing_files() {
        let dir = PrintDirectory::create().unwrap();
        let source = dir.0.join("한글 문서.v2.md");
        let rendered = dir.0.join("rendered.pdf");
        let data = b"%PDF-1.7\n";
        fs::write(&rendered, data).unwrap();
        fs::write(source.with_extension("pdf"), b"existing").unwrap();

        for index in 1..=2 {
            let path = save_unique(&rendered, &source).unwrap();
            assert_eq!(path, dir.0.join(format!("한글 문서.v2 ({index}).pdf")));
            assert_eq!(fs::read(path).unwrap(), data);
        }
        assert_eq!(fs::read(source.with_extension("pdf")).unwrap(), b"existing");
    }
}
