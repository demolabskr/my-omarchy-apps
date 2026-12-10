use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub const STUDIO: &str = "https://studio.youtube.com/";

#[derive(Clone)]
pub struct Channel {
    pub name: String,
    pub profile: usize,
    pub url: String,
}

#[derive(Clone, Default)]
pub struct Accounts {
    pub channels: Vec<Channel>,
    pub panels: [Option<usize>; 2],
}

pub fn channel_url(input: &str) -> Option<String> {
    let value = input.trim();
    if value.is_empty() || value == STUDIO {
        return Some(STUDIO.into());
    }
    let id = value
        .strip_prefix("https://studio.youtube.com/channel/")
        .or_else(|| value.strip_prefix("https://www.youtube.com/channel/"))
        .unwrap_or(value)
        .split(['/', '?', '#'])
        .next()?;
    if id.len() == 24
        && id.starts_with("UC")
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        Some(format!("{STUDIO}channel/{id}"))
    } else {
        None
    }
}

impl Accounts {
    pub fn load(root: &Path) -> io::Result<Self> {
        match fs::read_to_string(root.join("channels")) {
            Ok(text) => Self::parse(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    fn parse(text: &str) -> io::Result<Self> {
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid channel settings");
        let mut lines = text.lines();
        let (left, right) = lines
            .next()
            .and_then(|line| line.split_once('\t'))
            .ok_or_else(invalid)?;
        let channels = lines
            .map(|line| {
                let mut fields = line.splitn(3, '\t');
                let profile = fields
                    .next()
                    .and_then(|field| field.parse().ok())
                    .ok_or_else(invalid)?;
                let url = fields.next().and_then(channel_url).ok_or_else(invalid)?;
                let name = fields
                    .next()
                    .filter(|name| !name.is_empty())
                    .ok_or_else(invalid)?
                    .to_owned();
                Ok(Channel { name, profile, url })
            })
            .collect::<io::Result<Vec<_>>>()?;
        let panels = [left, right].map(|value| {
            value
                .parse::<usize>()
                .ok()
                .filter(|id| *id < channels.len())
        });
        Ok(Self { channels, panels })
    }

    pub fn save(&self, root: &Path) -> io::Result<()> {
        ensure_private_directory(root)?;
        let temp = root.join(format!(".channels.{}.tmp", std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)?;
        let format_id = |id: Option<usize>| id.map(|i| i.to_string()).unwrap_or_else(|| "-".into());
        let result = (|| {
            writeln!(
                file,
                "{}\t{}",
                format_id(self.panels[0]),
                format_id(self.panels[1])
            )?;
            for channel in &self.channels {
                writeln!(
                    file,
                    "{}\t{}\t{}",
                    channel.profile, channel.url, channel.name
                )?;
            }
            file.sync_all()?;
            fs::rename(&temp, root.join("channels"))
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }

    pub fn profile(root: &Path, id: usize) -> PathBuf {
        root.join("profiles").join(id.to_string())
    }

    pub fn profile_ids(&self) -> Vec<usize> {
        let mut ids: Vec<_> = self
            .channels
            .iter()
            .map(|channel| channel.profile)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }
}

pub fn ensure_private_directory(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_channels_share_a_login_with_separate_urls() {
        let data = Accounts::parse(
            "0\t1\n0\thttps://studio.youtube.com/channel/UC1234567890123456789012\t개인 채널\n0\thttps://studio.youtube.com/channel/UCabcdefghijklmnopqrstuv\t게임\n",
        ).unwrap();
        assert_eq!(data.panels, [Some(0), Some(1)]);
        assert_eq!(data.profile_ids(), [0]);
        assert_ne!(data.channels[0].url, data.channels[1].url);
    }

    #[test]
    fn normalizes_channel_links_and_rejects_other_sites() {
        let id = "UC1234567890123456789012";
        let url = format!("{STUDIO}channel/{id}");
        assert_eq!(channel_url(id), Some(url.clone()));
        assert_eq!(
            channel_url(&format!("https://www.youtube.com/channel/{id}?x=1")),
            Some(url)
        );
        assert_eq!(channel_url("https://example.org/"), None);
        assert_eq!(channel_url(""), Some(STUDIO.into()));
    }
}
