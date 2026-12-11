use crate::{AnyResult, checked_path};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::{fs::File, path::Path, process::Command};
use url::Url;

#[derive(Clone)]
pub struct Api(pub Url);

impl Api {
    fn request(&self, method: &str, path: &str, timeout: &str) -> Command {
        let mut cmd = Command::new("curl");
        cmd.args([
            "-q",
            "--fail-with-body",
            "--silent",
            "--show-error",
            "--connect-timeout",
            "5",
            "--max-time",
            timeout,
            "--request",
            method,
            "--url",
            self.0
                .join(&format!("/api/remote-render/{path}"))
                .unwrap()
                .as_str(),
        ]);
        cmd
    }

    fn json<T: DeserializeOwned>(mut cmd: Command) -> AnyResult<T> {
        let output = cmd.output()?;
        if !output.status.success() {
            let reason = serde_json::from_slice::<Value>(&output.stdout)
                .ok()
                .and_then(|json| json["error"].as_str().map(str::to_owned))
                .unwrap_or_else(|| String::from_utf8_lossy(&output.stderr).trim().to_owned());
            return Err(reason.into());
        }
        Ok(serde_json::from_slice(&output.stdout)?)
    }

    pub fn get<T: DeserializeOwned>(&self, path: &str) -> AnyResult<T> {
        Self::json(self.request("GET", path, "15"))
    }

    pub fn post<T: DeserializeOwned>(&self, path: &str, data: Value) -> AnyResult<T> {
        let mut cmd = self.request("POST", path, "10");
        cmd.args([
            "--header",
            "Content-Type: application/json",
            "--data-binary",
            &data.to_string(),
        ]);
        Self::json(cmd)
    }

    pub fn download(&self, job: &str, file: &str, tmp: &Path, size: u64) -> AnyResult<()> {
        let query = query(&[("job", job), ("path", file)]);
        let mut cmd = self.request("GET", &format!("file?{query}"), "300");
        let output = cmd
            .arg("--max-filesize")
            .arg(size.to_string())
            .arg("--output")
            .arg(tmp)
            .output()?;
        if !output.status.success() {
            return Err(
                format!("{file}: {}", String::from_utf8_lossy(&output.stderr).trim()).into(),
            );
        }
        if tmp.metadata()?.len() != size {
            return Err(format!("{file}: 내려받은 크기가 다릅니다").into());
        }
        Ok(())
    }

    pub fn backup(&self, deck: &str, job: Option<&str>, file: &Path) -> AnyResult<Value> {
        checked_path(deck)?;
        if !file.metadata()?.is_file() {
            return Err("MP4 파일을 선택하세요".into());
        }
        let mut fields = vec![("deck", deck)];
        if let Some(job) = job {
            fields.push(("job", job));
        }
        let mut cmd = self.request("PUT", &format!("backup?{}", query(&fields)), "7200");
        let path = file.canonicalize()?;
        let size = File::open(&path)?.metadata()?.len();
        cmd.args([
            "--header",
            "Content-Type: video/mp4",
            "--header",
            &format!("Content-Length: {size}"),
        ])
        .arg("--upload-file")
        .arg(path);
        Self::json(cmd)
    }
}

fn query(fields: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(fields)
        .finish()
}
