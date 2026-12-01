use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

use serde::Serialize;
use tempfile::NamedTempFile;

use crate::{
    lifecycle::{self, Edit},
    model::{invalid, Configuration},
    render::{render, GENERATED_HEADER},
    runtime::{Runtime, ServiceStatus},
};

#[cfg(test)]
use crate::model::{Route, Site};

pub struct Workspace {
    root: PathBuf,
}

#[derive(Serialize)]
pub struct Preview {
    pub model: Configuration,
    pub generated: String,
}

#[derive(Debug, Serialize)]
pub struct Check {
    pub revision: u64,
    pub path: PathBuf,
    pub output: String,
}

impl Workspace {
    pub fn local() -> io::Result<Self> {
        #[cfg(debug_assertions)]
        if let Some(root) = std::env::var_os("NGXSWAP_TEST_WORKSPACE") {
            let root = PathBuf::from(root);
            if !root.is_absolute() {
                return Err(invalid("NGXSWAP_TEST_WORKSPACE must be absolute"));
            }
            return Ok(Self { root });
        }
        let data = dirs::data_dir()
            .ok_or_else(|| io::Error::other("Could not find the application data directory"))?;
        Ok(Self {
            root: data.join("NgxSwap"),
        })
    }

    pub fn nginx_executable(&self) -> io::Result<PathBuf> {
        match fs::read(self.root.join("nginx-executable.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Ok(crate::nginx::EXECUTABLE.into())
            }
            Err(error) => Err(error),
        }
    }

    pub fn select_nginx(&self, executable: &Path) -> io::Result<()> {
        let _lock = self.lock()?;
        let current = self.nginx_executable()?;
        if current != executable && self.service_status(Some(&current))?.pid.is_some() {
            return Err(invalid(
                "Stop the managed Nginx before changing its executable",
            ));
        }
        crate::nginx::verify_executable(executable)?;
        if current != executable {
            let bytes = serde_json::to_vec(executable).map_err(io::Error::other)?;
            write_candidate(&self.root, &bytes)?
                .persist(self.root.join("nginx-executable.json"))?;
        }
        Ok(())
    }

    pub fn error_logs(&self, lines: usize) -> io::Result<crate::logs::LogTail> {
        self.filtered_logs(lines, crate::logs::LogLevel::All)
    }

    pub(crate) fn filtered_logs(
        &self,
        lines: usize,
        level: crate::logs::LogLevel,
    ) -> io::Result<crate::logs::LogTail> {
        crate::logs::tail(&self.root.join("nginx/nginx.log"), lines, level)
    }

    pub fn model_path(&self) -> PathBuf {
        self.root.join("config.json")
    }

    pub fn nginx_path(&self) -> PathBuf {
        self.root.join("nginx").join("nginx.conf")
    }

    pub fn load(&self) -> io::Result<Configuration> {
        let _lock = self.lock()?;
        self.load_locked()
    }

    fn sync_path(&self) -> PathBuf {
        self.root.join("config.sync")
    }

    fn load_locked(&self) -> io::Result<Configuration> {
        let interrupted = self.sync_path().try_exists()?;
        let (mut model, has_model) = match fs::read(self.model_path()) {
            Ok(bytes) => (
                serde_json::from_slice(&bytes).map_err(io::Error::other)?,
                true,
            ),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if !interrupted && self.nginx_path().try_exists()? {
                    return Err(invalid(format!(
                        "Current configuration is missing at {}",
                        self.model_path().display()
                    )));
                }
                (Configuration::default(), false)
            }
            Err(error) => return Err(error),
        };
        model.fill_legacy_ids();
        model.validate()?;
        if interrupted {
            let executable = self.nginx_executable()?;
            let path = self.nginx_path();
            let runtime = Runtime::new(&executable, path.clone());
            let previous = self.read_runtime()?;
            let running = runtime.status()?.pid;
            if has_model {
                let (candidate, _) = self.prepare_config(&runtime, &render(&model))?;
                candidate.persist(&path)?;
                if let Some(pid) = running {
                    runtime.reload(pid)?;
                }
            } else {
                if running.is_some() {
                    return Err(invalid(
                        "Cannot recover a running Nginx instance without config.json",
                    ));
                }
                if previous.is_some() {
                    fs::remove_file(path)?;
                }
            }
            fs::remove_file(self.sync_path())?;
        }
        Ok(model)
    }

    #[cfg(test)]
    fn set_site(&self, site: Site) -> io::Result<u64> {
        self.apply_edit(
            None,
            Edit::PutSite {
                site,
                project: Some(tests::TEST_PROJECT.into()),
                previous: None,
                create_only: false,
            },
        )
    }

    #[cfg(test)]
    fn set_route(&self, site: &str, route: Route) -> io::Result<u64> {
        self.apply_edit(
            None,
            Edit::PutRoute {
                new_site_port: None,
                project: Some(tests::TEST_PROJECT.into()),
                site: site.into(),
                route,
                previous: None,
                create_only: false,
            },
        )
    }

    pub fn apply_edit(&self, revision: Option<u64>, edit: Edit) -> io::Result<u64> {
        let _lock = self.lock()?;
        let mut model = self.load_locked()?;
        check_revision(&model, revision)?;
        lifecycle::edit(&mut model, edit)?;
        model.validate()?;
        model.revision = model
            .revision
            .checked_add(1)
            .ok_or_else(|| invalid("Configuration revision exhausted"))?;

        let bytes = serde_json::to_vec_pretty(&model).map_err(io::Error::other)?;
        let next_model = write_candidate(&self.root, &bytes)?;
        let executable = self.nginx_executable()?;
        let runtime = Runtime::new(&executable, self.nginx_path());
        self.sync_runtime(&runtime, &model, runtime.status()?.pid, Some(next_model))?;
        Ok(model.revision)
    }

    pub fn preview(&self) -> io::Result<Preview> {
        let model = self.load()?;
        Ok(Preview {
            generated: render(&model),
            model,
        })
    }

    pub fn validate(&self, executable: Option<&Path>) -> io::Result<Check> {
        let _lock = self.lock()?;
        let executable = self.runtime_executable(executable)?;
        let path = self.nginx_path();
        let runtime = Runtime::new(&executable, path.clone());
        let model = self.load_locked()?;
        let output = self.prepare_config(&runtime, &render(&model))?.1;
        Ok(Check {
            revision: model.revision,
            path,
            output,
        })
    }

    pub fn service_status(&self, executable: Option<&Path>) -> io::Result<ServiceStatus> {
        Runtime::new(&self.runtime_executable(executable)?, self.nginx_path()).status()
    }

    pub fn start(&self, executable: Option<&Path>) -> io::Result<ServiceStatus> {
        let _lock = self.lock()?;
        let executable = self.runtime_executable(executable)?;
        let runtime = Runtime::new(&executable, self.nginx_path());
        if runtime.status()?.pid.is_some() {
            return Err(invalid("NgxSwap Nginx is already running"));
        }
        let model = self.load_locked()?;
        if !self.model_path().try_exists()? {
            return Err(invalid("Create a site before starting Nginx"));
        }
        self.sync_runtime(&runtime, &model, None, None)?;
        runtime.start()
    }

    pub fn stop(&self, executable: Option<&Path>) -> io::Result<ServiceStatus> {
        let _lock = self.lock()?;
        Runtime::new(&self.runtime_executable(executable)?, self.nginx_path()).stop()
    }

    pub fn reload(&self) -> io::Result<ServiceStatus> {
        let _lock = self.lock()?;
        let executable = self.nginx_executable()?;
        let runtime = Runtime::new(&executable, self.nginx_path());
        let status = runtime.status()?;
        let pid = status
            .pid
            .ok_or_else(|| invalid("NgxSwap Nginx is not running"))?;
        self.sync_runtime(&runtime, &self.load_locked()?, Some(pid), None)?;
        Ok(status)
    }

    fn runtime_executable(&self, executable: Option<&Path>) -> io::Result<PathBuf> {
        executable.map_or_else(|| self.nginx_executable(), |path| Ok(path.into()))
    }

    fn prepare_config(
        &self,
        runtime: &Runtime<'_>,
        generated: &str,
    ) -> io::Result<(NamedTempFile, String)> {
        runtime.prepare_directory()?;
        let candidate = write_candidate(runtime.directory(), generated.as_bytes())?;
        let output = runtime.validate(candidate.path())?;
        Ok((candidate, output))
    }

    fn sync_runtime(
        &self,
        runtime: &Runtime<'_>,
        model: &Configuration,
        running: Option<u32>,
        next_model: Option<NamedTempFile>,
    ) -> io::Result<()> {
        let path = self.nginx_path();
        let previous = self.read_runtime()?;
        if running.is_some() && previous.is_none() {
            return Err(invalid(
                "The running instance has no configuration file. Stop it before continuing.",
            ));
        }

        let generated = render(model);
        let (candidate, _) = self.prepare_config(runtime, &generated)?;
        let changed = previous.as_deref() != Some(generated.as_str());
        let reload_pid = running.filter(|_| changed || next_model.is_none());
        // This empty marker survives interruption between the runtime and model writes.
        // On the next read, regenerate from the committed model under the same lock.
        let marked = changed && next_model.is_some();
        let backup = if changed {
            let backup = previous
                .as_deref()
                .map(|source| write_candidate(runtime.directory(), source.as_bytes()))
                .transpose()?;
            if marked {
                File::create_new(self.sync_path())?;
            }
            candidate.persist(&path)?;
            backup
        } else {
            None
        };

        let result = (|| {
            if let Some(pid) = reload_pid {
                runtime.reload(pid)?;
            }
            if let Some(next_model) = next_model {
                next_model.persist(self.model_path())?;
            }
            Ok::<_, io::Error>(())
        })();
        if let Err(error) = result {
            if !changed {
                return Err(error);
            }
            let restore = match backup {
                Some(file) => file.persist(&path).map(|_| ()).map_err(io::Error::from),
                None => fs::remove_file(&path),
            };
            restore.map_err(|cause| {
                io::Error::other(format!(
                    "{error}\nCould not restore {}: {cause}",
                    path.display()
                ))
            })?;
            if let Some(pid) = reload_pid {
                runtime.reload(pid).map_err(|cause| io::Error::other(format!(
                    "{error}\nThe previous runtime configuration was restored on disk, but recovery could not be confirmed: {cause}"
                )))?;
            }
            if marked {
                fs::remove_file(self.sync_path()).map_err(|cause| io::Error::other(format!(
                    "{error}\nThe previous runtime configuration was restored, but recovery could not be finalized: {cause}"
                )))?;
            }
            return Err(io::Error::other(format!(
                "{error}\nThe previous runtime configuration was restored."
            )));
        }
        if marked {
            fs::remove_file(self.sync_path()).map_err(|cause| {
                io::Error::other(format!(
                "Configuration was saved, but could not clear the interrupted-save marker: {cause}"
            ))
            })?;
        }
        Ok(())
    }

    fn read_runtime(&self) -> io::Result<Option<String>> {
        let path = self.nginx_path();
        match fs::read_to_string(&path) {
            Ok(source) if source.starts_with(GENERATED_HEADER) => Ok(Some(source)),
            Ok(_) => Err(invalid(format!(
                "Move the existing configuration before generating {}",
                path.display()
            ))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn lock(&self) -> io::Result<File> {
        fs::create_dir_all(&self.root)?;
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.root.join("config.lock"))?;
        file.lock()?;
        Ok(file)
    }
}

fn check_revision(model: &Configuration, revision: Option<u64>) -> io::Result<()> {
    if revision.is_some_and(|revision| revision != model.revision) {
        return Err(invalid("Configuration changed. Refresh and try again."));
    }
    Ok(())
}

#[cfg(test)]
mod advanced_tests;
#[cfg(test)]
mod tests;

fn write_candidate(directory: &Path, bytes: &[u8]) -> io::Result<NamedTempFile> {
    let mut file = tempfile::Builder::new()
        .prefix(".ngxswap-")
        .tempfile_in(directory)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    Ok(file)
}
