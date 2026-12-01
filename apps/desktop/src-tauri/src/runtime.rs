use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;

const WAIT_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Serialize)]
pub struct ServiceStatus {
    pub pid: Option<u32>,
}

pub(crate) struct Runtime<'a> {
    executable: &'a Path,
    config: PathBuf,
}

impl<'a> Runtime<'a> {
    pub fn new(executable: &'a Path, config: PathBuf) -> Self {
        Self { executable, config }
    }

    pub fn directory(&self) -> &Path {
        self.config
            .parent()
            .expect("main config has a parent directory")
    }

    fn log_path(&self) -> PathBuf {
        self.directory().join("nginx.log")
    }

    pub fn prepare_directory(&self) -> io::Result<()> {
        if !check_path(self.directory(), fs::FileType::is_dir)? {
            fs::create_dir_all(self.directory())?;
        }
        Ok(())
    }

    pub fn status(&self) -> io::Result<ServiceStatus> {
        let pid_path = self.directory().join("nginx.pid");
        if !check_path(self.directory(), fs::FileType::is_dir)?
            || !check_path(&pid_path, fs::FileType::is_file)?
        {
            return Ok(ServiceStatus { pid: None });
        }
        let contents = match fs::read_to_string(pid_path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(ServiceStatus { pid: None })
            }
            Err(error) => return Err(error),
        };
        if contents.trim().is_empty() {
            return Ok(ServiceStatus { pid: None });
        }
        let pid: u32 = contents
            .trim()
            .parse()
            .map_err(|_| io::Error::other("Invalid NgxSwap Nginx PID file"))?;
        if pid <= 1 || pid > i32::MAX as u32 {
            return Err(io::Error::other("Invalid NgxSwap Nginx PID"));
        }
        Ok(ServiceStatus {
            pid: self.is_master(pid)?.then_some(pid),
        })
    }

    pub fn validate(&self, config: &Path) -> io::Result<String> {
        check_path(&self.directory().join("nginx.pid"), fs::FileType::is_file)?;
        check_path(&self.log_path(), fs::FileType::is_file)?;
        let output = self.command(config).arg("-t").output()?;
        let diagnostics = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        )
        .trim()
        .to_owned();
        if !output.status.success()
            || diagnostics.lines().any(|line| {
                line.contains("[warn] conflicting server name ")
                    && line.trim_end().ends_with(", ignored")
            })
        {
            return Err(io::Error::other(format!(
                "Nginx validation failed ({}):\n{diagnostics}",
                output.status
            )));
        }
        Ok(diagnostics)
    }

    pub fn start(&self) -> io::Result<ServiceStatus> {
        let mut diagnostics = tempfile::tempfile()?;
        let result = self
            .command(&self.config)
            .stdout(Stdio::null())
            .stderr(Stdio::from(diagnostics.try_clone()?))
            .status()?;
        if !result.success() {
            let mut stderr = String::new();
            diagnostics.rewind()?;
            diagnostics.read_to_string(&mut stderr)?;
            return Err(io::Error::other(format!(
                "Nginx failed to start ({result}):\n{}\nLog: {}",
                stderr.trim(),
                self.log_path().display()
            )));
        }
        wait_for("Nginx did not start a worker", || {
            let status = self.status()?;
            if let Some(pid) = status.pid {
                if !workers(pid)?.is_empty() {
                    return Ok(Some(status));
                }
            }
            Ok(None)
        })
    }

    pub fn stop(&self) -> io::Result<ServiceStatus> {
        let status = self.status()?;
        let Some(pid) = status.pid else {
            return Ok(status);
        };
        self.signal(pid, "QUIT")?;
        wait_for("Nginx is still shutting down", || {
            Ok((!self.is_master(pid)?).then_some(ServiceStatus { pid: None }))
        })
    }

    pub fn reload(&self, pid: u32) -> io::Result<()> {
        let previous = workers(pid)?;
        let log_path = self.log_path();
        let mut log = BufReader::new(fs::File::open(&log_path)?);
        log.seek(SeekFrom::End(0))?;
        let master_notice = format!("notice] {pid}#");
        let master_error = format!("emerg] {pid}#");
        let mut reconfiguring = false;
        let mut starting_workers = false;
        let mut diagnostic = None;
        self.signal(pid, "HUP")?;
        let timeout = format!(
            "Nginx did not finish handing off to new workers. Log: {}",
            log_path.display()
        );
        let result = wait_for(&timeout, || {
            if !self.is_master(pid)? {
                return Err(io::Error::other("Nginx exited during reload"));
            }
            let mut line = Vec::new();
            while !starting_workers && log.read_until(b'\n', &mut line)? > 0 {
                let text = String::from_utf8_lossy(&line);
                if let Some((_, message)) = text.split_once(" [") {
                    if message.starts_with(&master_notice) {
                        let message = message.trim_end();
                        // Ignore a handoff from a cycle that started before this log cursor.
                        reconfiguring |= message.ends_with(": reconfiguring");
                        starting_workers =
                            reconfiguring && message.ends_with(": start worker processes");
                    }
                    if message.starts_with(&master_error) {
                        diagnostic = Some(text.trim_end().to_owned());
                    }
                }
                line.clear();
            }
            if !starting_workers {
                return Ok(None);
            }
            let current = workers(pid)?;
            Ok(
                (!current.is_empty() && current.iter().all(|worker| !previous.contains(worker)))
                    .then_some(()),
            )
        });
        result.map_err(|error| match diagnostic {
            Some(diagnostic) => io::Error::new(error.kind(), format!("{error}\n{diagnostic}")),
            None => error,
        })
    }

    fn command(&self, config: &Path) -> Command {
        let mut command = Command::new(self.executable);
        command
            .args(["-e", "stderr"])
            .arg("-p")
            .arg(self.directory())
            .arg("-c")
            .arg(config);
        command
    }

    fn is_master(&self, pid: u32) -> io::Result<bool> {
        let output = Command::new("/bin/ps")
            .args(["-ww", "-p", &pid.to_string(), "-o", "command="])
            .output()?;
        if !output.status.success()
            && (output.status.code() != Some(1) || !output.stderr.is_empty())
        {
            return Err(io::Error::other(format!(
                "Could not inspect Nginx PID {pid}: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        let expected = format!(
            "nginx: master process {} -e stderr -p {} -c {}",
            self.executable.display(),
            self.directory().display(),
            self.config.display()
        );
        Ok(String::from_utf8_lossy(&output.stdout).trim() == expected)
    }

    fn signal(&self, pid: u32, signal: &str) -> io::Result<()> {
        if !self.is_master(pid)? {
            return Err(io::Error::other(format!(
                "PID {pid} is no longer the NgxSwap Nginx master"
            )));
        }
        let output = Command::new("/bin/kill")
            .args(["-s", signal, &pid.to_string()])
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "Could not send {signal} to Nginx: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        Ok(())
    }
}

fn workers(pid: u32) -> io::Result<Vec<u32>> {
    let output = Command::new("/usr/bin/pgrep")
        .args(["-P", &pid.to_string()])
        .output()?;
    match output.status.code() {
        Some(0) => {}
        Some(1) => return Ok(Vec::new()),
        _ => {
            return Err(io::Error::other(format!(
                "Could not inspect Nginx workers: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )))
        }
    }
    let pids = String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(",");
    let output = Command::new("/bin/ps")
        .args(["-ww", "-p", &pids, "-o", "pid=,command="])
        .output()?;
    if !output.status.success() && (output.status.code() != Some(1) || !output.stderr.is_empty()) {
        return Err(io::Error::other(format!(
            "Could not inspect Nginx worker titles: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let (pid, title) = line.trim().split_once(char::is_whitespace)?;
            matches!(
                title.trim(),
                "nginx: worker process" | "nginx: worker process (nginx)"
            )
            .then(|| pid.parse().map_err(io::Error::other))
        })
        .collect()
}

fn check_path(path: &Path, expected: impl FnOnce(&fs::FileType) -> bool) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if expected(&metadata.file_type()) => Ok(true),
        Ok(_) => Err(io::Error::other(format!(
            "Unexpected NgxSwap runtime path type: {}",
            path.display()
        ))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn wait_for<T>(
    timeout_message: &str,
    mut observe: impl FnMut() -> io::Result<Option<T>>,
) -> io::Result<T> {
    let deadline = Instant::now() + WAIT_TIMEOUT;
    loop {
        if let Some(result) = observe()? {
            return Ok(result);
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(io::ErrorKind::TimedOut, timeout_message));
        }
        thread::sleep(Duration::from_millis(60));
    }
}
