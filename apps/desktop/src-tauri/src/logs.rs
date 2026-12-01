use std::{
    fs,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

const LIMIT: u64 = 256 * 1024;

#[derive(Serialize)]
pub struct LogTail {
    pub path: PathBuf,
    pub text: String,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LogLevel {
    All,
    Warning,
    Error,
}

impl LogLevel {
    fn matches(self, line: &str) -> bool {
        // Nginx puts the severity immediately after the 19-byte timestamp.
        let level = line
            .get(19..)
            .and_then(|suffix| suffix.strip_prefix(" ["))
            .and_then(|suffix| suffix.split_once("] "))
            .map(|(level, _)| level);
        match self {
            Self::All => true,
            Self::Warning => level == Some("warn"),
            Self::Error => matches!(level, Some("error" | "crit" | "alert" | "emerg")),
        }
    }
}

pub(crate) fn tail(path: &Path, lines: usize, level: LogLevel) -> io::Result<LogTail> {
    if !(1..=1000).contains(&lines) {
        return Err(crate::model::invalid(
            "Log line count must be between 1 and 1000",
        ));
    }
    match fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.is_file() => {
            return Err(io::Error::other("The Nginx log path is not a regular file"))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(LogTail {
                path: path.into(),
                text: String::new(),
            })
        }
        Err(error) => return Err(error),
        Ok(_) => {}
    }
    let mut file = fs::File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(LIMIT);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(LIMIT).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let text = if start > 0 {
        text.split_once('\n').map_or("", |(_, tail)| tail)
    } else {
        &text
    };
    let mut tail: Vec<_> = text
        .lines()
        .rev()
        .filter(|line| level.matches(line))
        .take(lines)
        .collect();
    tail.reverse();
    Ok(LogTail {
        path: path.into(),
        text: tail.join("\n"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_severity_before_taking_recent_lines() -> io::Result<()> {
        let log = tempfile::NamedTempFile::new()?;
        fs::write(
            log.path(),
            concat!(
                "2026/11/26 12:00:00 [warn] warning\n",
                "2026/11/26 12:00:01 [error] upstream failed\n",
                "2026/11/26 12:00:02 [emerg] bind failed\n",
                "2026/11/26 12:00:03 [notice] a message mentioning [warn] text\n",
            ),
        )?;

        let warnings = tail(log.path(), 1, LogLevel::Warning)?.text;
        assert!(warnings.ends_with("[warn] warning"));
        let errors = tail(log.path(), 2, LogLevel::Error)?.text;
        assert_eq!(
            errors.lines().collect::<Vec<_>>(),
            [
                "2026/11/26 12:00:01 [error] upstream failed",
                "2026/11/26 12:00:02 [emerg] bind failed",
            ],
        );
        assert!(tail(log.path(), 1, LogLevel::All)?
            .text
            .contains("[notice]"));
        Ok(())
    }
}
