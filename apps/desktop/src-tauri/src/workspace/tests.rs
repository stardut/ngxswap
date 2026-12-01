use super::*;
use crate::model::{Project, RouteMatch};

pub(super) const TEST_PROJECT: &str = "workspace-test-project";

pub(super) fn site(name: &str, enabled: bool, directives: Vec<String>) -> Site {
    Site {
        id: String::new(),
        project_id: TEST_PROJECT.into(),
        name: name.into(),
        port: 18881,
        aliases: Vec::new(),
        listen: Vec::new(),
        tls: None,
        advanced: String::new(),
        enabled,
        directives,
        routes: Vec::new(),
    }
}

pub(super) fn route(pattern: &str, enabled: bool) -> Route {
    Route {
        id: String::new(),
        project_id: TEST_PROJECT.into(),
        matcher: RouteMatch::PreferredPrefix,
        advanced: String::new(),
        pattern: pattern.into(),
        target: "http://127.0.0.1:18882/api/".into(),
        enabled,
        directives: vec!["proxy_set_header Host $host;".into()],
    }
}

pub(super) fn model_workspace(directory: &Path) -> Workspace {
    let workspace = Workspace {
        root: directory.into(),
    };
    fs::write(
        directory.join("nginx-executable.json"),
        serde_json::to_vec("/usr/bin/true").unwrap(),
    )
    .unwrap();
    seed_project(&workspace);
    workspace
}

pub(super) fn seed_project(workspace: &Workspace) {
    let mut model = Configuration::default();
    model.projects.push(Project {
        id: TEST_PROJECT.into(),
        name: "Test project".into(),
        enabled: true,
        domain_order: Vec::new(),
    });
    fs::write(workspace.model_path(), serde_json::to_vec(&model).unwrap()).unwrap();
}

#[test]
fn configuration_is_shared_and_disabled_routes_stay_in_the_model() {
    let directory = tempfile::tempdir().unwrap();
    let writer = model_workspace(directory.path());
    let reader = Workspace {
        root: directory.path().into(),
    };

    assert_eq!(reader.load().unwrap().revision, 0);
    assert_eq!(
        writer
            .set_site(site("dev.example.test", true, vec![]))
            .unwrap(),
        1
    );
    assert_eq!(
        writer
            .set_route("DEV.example.test", route("/api/", true))
            .unwrap(),
        2
    );
    assert_eq!(
        writer
            .set_route("dev.example.test", route("/disabled/", false))
            .unwrap(),
        3
    );
    let mut duplicate = route("/api/", true);
    duplicate.matcher = RouteMatch::Prefix;
    assert!(writer.set_route("dev.example.test", duplicate).is_err());

    let mut regex = route(r"^/v\d{1,2}/", true);
    regex.matcher = RouteMatch::Regex;
    assert!(writer
        .set_route("dev.example.test", regex)
        .unwrap_err()
        .to_string()
        .contains("omit the URI"));

    let mut invalid_directive = route("/invalid/", true);
    invalid_directive.directives = vec![r#"proxy_set_header X a"; return 204; # ""#.into()];
    assert!(writer
        .set_route("dev.example.test", invalid_directive)
        .is_err());

    let mut updated = route("/api/", true);
    updated.target = "http://127.0.0.1:18883/api/".into();
    assert_eq!(writer.set_route("dev.example.test", updated).unwrap(), 4);
    let preview = reader.preview().unwrap();
    assert_eq!(preview.model.revision, 4);
    assert_eq!(preview.model.sites[0].routes.len(), 2);
    assert!(preview.generated.contains("location ^~ \"/api/\""));
    assert!(preview
        .generated
        .contains("proxy_pass \"http://127.0.0.1:18883/api/\";"));
    assert!(!preview.generated.contains("/disabled/"));
    assert_eq!(
        fs::read_to_string(reader.nginx_path()).unwrap(),
        preview.generated
    );
}

#[test]
fn existing_manual_configuration_is_preserved() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = model_workspace(directory.path());
    workspace
        .set_site(site("dev.example.test", true, vec![]))
        .unwrap();
    fs::write(workspace.nginx_path(), "# Existing manual configuration\n").unwrap();
    let error = workspace
        .start(Some(Path::new("/nonexistent/nginx")))
        .unwrap_err();
    assert!(error
        .to_string()
        .contains("Move the existing configuration"));
    assert_eq!(
        fs::read_to_string(workspace.nginx_path()).unwrap(),
        "# Existing manual configuration\n"
    );
}

#[test]
fn stale_edit_cannot_replace_newer_configuration() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = model_workspace(directory.path());
    workspace
        .set_site(site("dev.example.test", true, vec![]))
        .unwrap();
    let generated = fs::read_to_string(workspace.nginx_path()).unwrap();
    let error = workspace
        .apply_edit(
            Some(0),
            Edit::Delete {
                item: crate::lifecycle::Item::Site {
                    site: "dev.example.test".into(),
                },
            },
        )
        .unwrap_err();
    assert!(error.to_string().contains("Refresh"));
    assert_eq!(workspace.load().unwrap().revision, 1);
    assert_eq!(
        fs::read_to_string(workspace.nginx_path()).unwrap(),
        generated
    );
}

#[test]
fn an_interrupted_save_rebuilds_runtime_from_the_committed_configuration() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = model_workspace(directory.path());
    workspace
        .set_site(site("dev.example.test", true, vec![]))
        .unwrap();
    let committed = workspace.load().unwrap();
    let mut unfinished = workspace.load().unwrap();
    unfinished.sites[0].name = "uncommitted.example.test".into();
    File::create_new(workspace.sync_path()).unwrap();
    fs::write(workspace.nginx_path(), render(&unfinished)).unwrap();

    assert_eq!(workspace.load().unwrap().revision, committed.revision);
    assert_eq!(
        fs::read_to_string(workspace.nginx_path()).unwrap(),
        render(&committed)
    );
    assert!(!workspace.sync_path().exists());
}

#[test]
fn missing_model_does_not_replace_an_existing_generated_file() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = model_workspace(directory.path());
    workspace
        .set_site(site("dev.example.test", true, vec![]))
        .unwrap();
    let generated = fs::read_to_string(workspace.nginx_path()).unwrap();
    fs::remove_file(workspace.model_path()).unwrap();

    let error = workspace.start(None).unwrap_err();
    assert!(error
        .to_string()
        .contains("Current configuration is missing"));
    assert_eq!(
        fs::read_to_string(workspace.nginx_path()).unwrap(),
        generated
    );
}

#[test]
#[ignore = "requires a local Nginx binary"]
fn preserves_current_configuration_when_nginx_rejects_a_save() {
    let executable = std::env::var_os("NGXSWAP_TEST_NGINX")
        .expect("set NGXSWAP_TEST_NGINX to the Nginx executable");
    let executable = Path::new(&executable);
    let directory = tempfile::tempdir().unwrap();
    let workspace = Workspace {
        root: directory.path().into(),
    };
    seed_project(&workspace);
    workspace.select_nginx(executable).unwrap();
    workspace
        .set_site(site(
            "dev.example.test",
            true,
            vec!["add_header X-Test \"a # b; c {}\";".into()],
        ))
        .unwrap();
    workspace
        .set_route("dev.example.test", route("/api/", true))
        .unwrap();
    let current = fs::read_to_string(workspace.nginx_path()).unwrap();

    let error = workspace
        .set_site(site(
            "invalid.example.test",
            true,
            vec!["unsupported_directive on".into()],
        ))
        .unwrap_err();
    assert!(error.to_string().contains("unknown directive"));
    assert_eq!(workspace.load().unwrap().revision, 2);
    assert_eq!(workspace.load().unwrap().sites.len(), 1);
    assert_eq!(fs::read_to_string(workspace.nginx_path()).unwrap(), current);
}

#[test]
fn foreign_pid_is_not_a_managed_instance() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = Workspace {
        root: directory.path().into(),
    };
    fs::create_dir(directory.path().join("nginx")).unwrap();
    fs::write(
        directory.path().join("nginx/nginx.pid"),
        std::process::id().to_string(),
    )
    .unwrap();

    let executable = Path::new(crate::nginx::EXECUTABLE);
    assert_eq!(
        workspace.service_status(Some(executable)).unwrap().pid,
        None
    );
    assert_eq!(workspace.stop(Some(executable)).unwrap().pid, None);
}

#[cfg(unix)]
#[test]
fn runtime_does_not_follow_a_pid_symlink() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = Workspace {
        root: directory.path().into(),
    };
    fs::create_dir(directory.path().join("nginx")).unwrap();
    let external = directory.path().join("external.pid");
    fs::write(&external, "1234").unwrap();
    std::os::unix::fs::symlink(&external, directory.path().join("nginx/nginx.pid")).unwrap();

    let executable = Path::new("/nonexistent/nginx");
    assert!(workspace
        .service_status(Some(executable))
        .unwrap_err()
        .to_string()
        .contains("runtime path type"));
    assert!(workspace
        .validate(Some(executable))
        .unwrap_err()
        .to_string()
        .contains("runtime path type"));
    assert_eq!(fs::read_to_string(external).unwrap(), "1234");
}

#[test]
#[ignore = "requires a local Nginx binary"]
fn starts_reloads_and_stops_an_isolated_proxy() {
    use std::net::TcpListener;

    let executable = std::env::var_os("NGXSWAP_TEST_NGINX")
        .expect("set NGXSWAP_TEST_NGINX to the Nginx executable");
    let executable = Path::new(&executable);
    let directory = tempfile::tempdir().unwrap();
    let workspace = Workspace {
        root: directory.path().into(),
    };
    let _cleanup = StopTestNginx {
        workspace: &workspace,
        executable,
    };

    let bind = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = bind.local_addr().unwrap().port();
    drop(bind);
    seed_project(&workspace);
    workspace.select_nginx(executable).unwrap();
    let mut proxy = site("dev.example.test", true, vec![]);
    proxy.port = port;
    workspace.set_site(proxy).unwrap();
    let mut api = route("/api/", true);
    api.target = format!("http://127.0.0.1:{}", upstream("first", 1));
    workspace.set_route("dev.example.test", api).unwrap();

    let master = workspace.start(None).unwrap().pid.unwrap();
    assert_eq!(request(port), "first");
    let mut api = route("/api/", true);
    api.target = format!("http://127.0.0.1:{}", upstream("second", 4));
    workspace.set_route("dev.example.test", api).unwrap();
    assert_eq!(workspace.service_status(None).unwrap().pid, Some(master));
    assert_eq!(request(port), "second");

    let generated = fs::read_to_string(workspace.nginx_path()).unwrap();
    let occupied = TcpListener::bind("0.0.0.0:0").unwrap();
    let mut conflicting = site("conflict.example.test", true, vec![]);
    conflicting.port = occupied.local_addr().unwrap().port();
    let error = workspace.set_site(conflicting).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("previous runtime configuration was restored"),
        "{error}"
    );
    assert_eq!(
        fs::read_to_string(workspace.nginx_path()).unwrap(),
        generated
    );
    assert_eq!(workspace.load().unwrap().revision, 3);
    assert_eq!(request(port), "second");

    let mut unfinished = workspace.load().unwrap();
    unfinished.sites[0].routes[0].target =
        format!("http://127.0.0.1:{}", upstream("unfinished", 1));
    File::create_new(workspace.sync_path()).unwrap();
    fs::write(workspace.nginx_path(), render(&unfinished)).unwrap();
    Runtime::new(executable, workspace.nginx_path())
        .reload(master)
        .unwrap();
    assert_eq!(request(port), "unfinished");

    assert_eq!(workspace.load().unwrap().revision, 3);
    assert_eq!(request(port), "second");
    assert!(!workspace.sync_path().exists());

    workspace.stop(None).unwrap();
    // Old generated files may include a snapshot. Starting rebuilds from the current model.
    fs::write(
        workspace.nginx_path(),
        format!("{generated}\n# NgxSwap applied model\n# legacy\n"),
    )
    .unwrap();
    workspace.start(None).unwrap();
    assert_eq!(
        fs::read_to_string(workspace.nginx_path()).unwrap(),
        generated
    );
    assert_eq!(request(port), "second");
    workspace
        .apply_edit(
            None,
            Edit::Delete {
                item: crate::lifecycle::Item::Site {
                    site: "dev.example.test".into(),
                },
            },
        )
        .unwrap();
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());

    assert_eq!(workspace.stop(Some(executable)).unwrap().pid, None);
    assert_eq!(
        workspace.service_status(Some(executable)).unwrap().pid,
        None
    );
}

fn upstream(body: &'static str, responses: usize) -> u16 {
    use std::{
        io::BufRead,
        net::TcpListener,
        thread,
        time::{Duration, Instant},
    };

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(25);
        let mut remaining = responses;
        while remaining > 0 && Instant::now() < deadline {
            match listener.accept() {
                Ok((stream, _)) => {
                    stream
                        .set_read_timeout(Some(Duration::from_secs(2)))
                        .unwrap();
                    let mut reader = io::BufReader::new(stream);
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                            break;
                        }
                    }
                    write!(
                        reader.get_mut(),
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .unwrap();
                    remaining -= 1;
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(20))
                }
                Err(error) => panic!("{error}"),
            }
        }
    });
    port
}

fn request(port: u16) -> String {
    use std::{io::Read, net::TcpStream, time::Duration};

    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    write!(
        stream,
        "GET /api/ HTTP/1.1\r\nHost: dev.example.test\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
    response.split_once("\r\n\r\n").unwrap().1.into()
}

struct StopTestNginx<'a> {
    workspace: &'a Workspace,
    executable: &'a Path,
}

impl Drop for StopTestNginx<'_> {
    fn drop(&mut self) {
        let prefix = self.workspace.root.join("nginx");
        if prefix.join("nginx.pid").is_file() {
            let _ = std::process::Command::new(self.executable)
                .args(["-e", "stderr", "-p"])
                .arg(prefix)
                .arg("-c")
                .arg(self.workspace.nginx_path())
                .args(["-s", "quit"])
                .output();
        }
    }
}
