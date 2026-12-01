use super::{
    tests::{model_workspace, route, seed_project, site},
    *,
};
use crate::{
    lifecycle::Item,
    model::{Tls, Upstream},
};

#[test]
fn moving_a_route_preserves_its_settings() {
    let data = tempfile::tempdir().unwrap();
    let workspace = model_workspace(data.path());
    let name = "order.example.test";
    workspace.set_site(site(name, true, vec![])).unwrap();
    workspace.set_route(name, route("/first/", true)).unwrap();
    let second = route("/second/", false);
    let item = Item::Route {
        site: name.into(),
        matcher: second.matcher,
        pattern: second.pattern.clone(),
    };
    workspace.set_route(name, second).unwrap();
    workspace
        .apply_edit(None, Edit::Move { item, position: 1 })
        .unwrap();
    let model = workspace.load().unwrap();
    assert_eq!(model.sites[0].routes[0].pattern, "/second/");
    assert!(!model.sites[0].routes[0].enabled);
}

#[test]
fn rejects_fragments_that_escape_their_context_or_override_generated_fields() {
    let data = tempfile::tempdir().unwrap();
    let workspace = model_workspace(data.path());
    let name = "fragments.example.test";
    workspace.set_site(site(name, true, vec![])).unwrap();

    for value in [
        "} server { listen 80; }",
        "if ($host) { include /tmp/other.conf; }",
        "proxy_pass http://other;",
        "if ($host) { proxy_pass http://other; }",
        "if ($host) { return 204;",
    ] {
        let mut path = route("/api/", true);
        path.advanced = value.into();
        assert!(workspace.set_route(name, path).is_err(), "{value}");
    }

    let mut path = route("/api/", true);
    path.advanced =
        "proxy_set_header X-Test ${host};\nif ($request_method = OPTIONS) {\n    return 204;\n}"
            .into();
    workspace.set_route(name, path).unwrap();
    assert!(workspace
        .preview()
        .unwrap()
        .generated
        .contains("if ($request_method = OPTIONS) {"));
}

#[test]
fn prevents_removing_a_still_referenced_upstream() {
    let data = tempfile::tempdir().unwrap();
    let workspace = model_workspace(data.path());
    workspace
        .set_site(site("upstream.example.test", true, vec![]))
        .unwrap();
    workspace
        .apply_edit(
            None,
            Edit::PutUpstream {
                upstream: Upstream {
                    id: String::new(),
                    name: "dev_backend".into(),
                    servers: vec!["127.0.0.1:9090".into()],
                    advanced: String::new(),
                },
                previous: None,
                create_only: true,
            },
        )
        .unwrap();
    let mut path = route("/api/", true);
    path.target = "http://dev_backend/api/".into();
    path.advanced = "\n# NgxSwap applied model\nproxy_set_header X-Test ${host};".into();
    workspace.set_route("upstream.example.test", path).unwrap();

    let selector = || Item::Upstream {
        name: "dev_backend".into(),
    };
    assert!(workspace
        .apply_edit(None, Edit::Delete { item: selector() })
        .is_err());
    assert_eq!(workspace.load().unwrap().upstreams.len(), 1);
}

#[test]
#[ignore = "requires the local Nginx, openssl and curl binaries"]
fn https_alias_upstream_and_nested_directives_work_in_nginx() {
    use crate::nginx::EXECUTABLE;
    use std::{net::TcpListener, process::Command, str};

    let data = tempfile::tempdir().unwrap();
    let workspace = Workspace {
        root: data.path().into(),
    };
    let _stop = Stop(&workspace);
    seed_project(&workspace);
    let certificate = data.path().join("test.pem");
    let key = data.path().join("test.key");
    let openssl = data.path().join("openssl.cnf");
    fs::write(&openssl, "[req]\ndistinguished_name=subject\nx509_extensions=ext\nprompt=no\n[subject]\nCN=alias.ngxswap.test\n[ext]\nsubjectAltName=DNS:alias.ngxswap.test\n").unwrap();
    let output = Command::new("/usr/bin/openssl")
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1", "-config",
        ])
        .arg(openssl)
        .arg("-out")
        .arg(&certificate)
        .arg("-keyout")
        .arg(&key)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let listener_a = TcpListener::bind("127.0.0.1:0").unwrap();
    let listener_b = TcpListener::bind("127.0.0.1:0").unwrap();
    let http_port = listener_a.local_addr().unwrap().port();
    let tls_port = listener_b.local_addr().unwrap().port();
    drop((listener_a, listener_b));
    let mut fixture = site("https.ngxswap.test", true, vec![]);
    fixture.port = 0;
    fixture.listen = vec![
        format!("127.0.0.1:{http_port}"),
        format!("127.0.0.1:{tls_port} ssl"),
    ];
    fixture.aliases = vec!["alias.ngxswap.test".into(), "*.extra.ngxswap.test".into()];
    fixture.tls = Some(Tls {
        certificate: certificate.display().to_string(),
        key: key.display().to_string(),
    });
    let executable = std::env::var_os("NGXSWAP_TEST_NGINX")
        .map(PathBuf::from)
        .unwrap_or_else(|| EXECUTABLE.into());
    let executable = executable.canonicalize().unwrap();
    workspace.select_nginx(&executable).unwrap();
    assert_eq!(workspace.nginx_executable().unwrap(), executable);
    workspace.set_site(fixture).unwrap();
    workspace
        .apply_edit(
            None,
            Edit::PutUpstream {
                upstream: Upstream {
                    id: String::new(),
                    name: "fixture_upstream".into(),
                    servers: vec!["127.0.0.1:19991 weight=2".into()],
                    advanced: "keepalive 4;".into(),
                },
                previous: None,
                create_only: true,
            },
        )
        .unwrap();
    let mut path = route("/api/", true);
    path.target = "http://fixture_upstream".into();
    path.advanced = "if ($request_method = OPTIONS) {\n    return 204;\n}".into();
    workspace.set_route("https.ngxswap.test", path).unwrap();
    let started = workspace.start(None).unwrap();
    let output = Command::new("/usr/bin/curl")
        .args([
            "--noproxy",
            "*",
            "-fsS",
            "-o",
            "/dev/null",
            "-w",
            "%{http_code}",
            "--max-time",
            "3",
            "--cacert",
        ])
        .arg(&certificate)
        .args([
            "--resolve",
            &format!("alias.ngxswap.test:{tls_port}:127.0.0.1"),
            "-X",
            "OPTIONS",
            &format!("https://alias.ngxswap.test:{tls_port}/api/"),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(str::from_utf8(&output.stdout).unwrap(), "204");
    assert_eq!(workspace.reload().unwrap().pid, started.pid);
    assert!(workspace
        .error_logs(30)
        .unwrap()
        .text
        .contains("start worker"));
    workspace.stop(None).unwrap();
}

struct Stop<'a>(&'a Workspace);
impl Drop for Stop<'_> {
    fn drop(&mut self) {
        let _ = self.0.stop(None);
    }
}

#[test]
fn projects_can_use_separate_paths_on_one_domain() {
    let data = tempfile::tempdir().unwrap();
    let workspace = model_workspace(data.path());
    let domain = "shared.example.test";
    for name in ["示例项目", "共享服务"] {
        workspace
            .apply_edit(
                None,
                Edit::PutProject {
                    project: None,
                    name: name.into(),
                },
            )
            .unwrap();
    }
    let put_route = |project: &str, pattern: &str, previous: Option<&str>| Edit::PutRoute {
        site: domain.into(),
        new_site_port: Some(8081),
        project: Some(project.into()),
        route: route(pattern, true),
        previous: previous.map(|pattern| crate::lifecycle::RouteKey {
            matcher: crate::model::RouteMatch::PreferredPrefix,
            pattern: pattern.into(),
        }),
        create_only: false,
    };
    workspace
        .apply_edit(None, put_route("示例项目", "/series/", None))
        .unwrap();
    workspace
        .apply_edit(None, put_route("共享服务", "/video/", None))
        .unwrap();

    let current = workspace.preview().unwrap();
    assert_eq!(current.model.sites.len(), 1);
    assert_eq!(current.generated.matches("    server {").count(), 1);
    assert!(current.generated.contains("location ^~ \"/series/\""));
    assert!(current.generated.contains("location ^~ \"/video/\""));

    for edit in [
        put_route("共享服务", "/series/", None),
        put_route("共享服务", "/renamed/", Some("/series/")),
    ] {
        let error = workspace.apply_edit(None, edit).unwrap_err().to_string();
        assert!(
            error.contains("示例项目") && error.contains("/series/"),
            "{error}"
        );
    }
    assert_eq!(workspace.load().unwrap().revision, current.model.revision);

    workspace
        .apply_edit(None, put_route("示例项目", "/series/extra/", None))
        .unwrap();
    workspace
        .apply_edit(
            None,
            Edit::Enable {
                item: Item::Route {
                    site: domain.into(),
                    matcher: crate::model::RouteMatch::PreferredPrefix,
                    pattern: "/series/extra/".into(),
                },
                enabled: false,
            },
        )
        .unwrap();
    let one_route_off = workspace.preview().unwrap().generated;
    assert!(one_route_off.contains("location ^~ \"/series/\""));
    assert!(!one_route_off.contains("/series/extra/"));

    for enabled in [false, true] {
        workspace
            .apply_edit(
                None,
                Edit::Enable {
                    item: Item::Project {
                        project: "示例项目".into(),
                    },
                    enabled,
                },
            )
            .unwrap();
        let generated = workspace.preview().unwrap().generated;
        assert_eq!(generated.contains("location ^~ \"/series/\""), enabled);
        assert!(!generated.contains("/series/extra/"));
        assert!(generated.contains("location ^~ \"/video/\""));
    }

    let item = || Item::Project {
        project: "共享服务".into(),
    };
    workspace
        .apply_edit(
            None,
            Edit::Enable {
                item: item(),
                enabled: false,
            },
        )
        .unwrap();
    let stopped = workspace.preview().unwrap();
    assert!(stopped.generated.contains("location ^~ \"/series/\""));
    assert!(!stopped.generated.contains("location ^~ \"/video/\""));
    workspace
        .apply_edit(None, Edit::Delete { item: item() })
        .unwrap();
    let deleted = workspace.preview().unwrap();
    assert_eq!(deleted.generated, stopped.generated);
    assert!(deleted.model.project("共享服务").is_err());
    assert!(deleted.model.sites[0]
        .routes
        .iter()
        .all(|route| route.pattern != "/video/"));
}

#[test]
fn reordering_respects_project_boundaries_on_shared_domains() {
    let data = tempfile::tempdir().unwrap();
    let workspace = model_workspace(data.path());
    let shared = "shared.example.test";
    let second = "second.example.test";
    for name in ["Series", "Video"] {
        workspace
            .apply_edit(
                None,
                Edit::PutProject {
                    project: None,
                    name: name.into(),
                },
            )
            .unwrap();
    }
    for (site, project, pattern) in [
        (shared, "Series", "/episodes"),
        (shared, "Video", "/video"),
        (shared, "Series", "/review"),
        (second, "Series", "/"),
        (second, "Video", "/check"),
    ] {
        workspace
            .apply_edit(
                None,
                Edit::PutRoute {
                    site: site.into(),
                    new_site_port: Some(8081),
                    project: Some(project.into()),
                    route: route(pattern, true),
                    previous: None,
                    create_only: true,
                },
            )
            .unwrap();
    }

    let original = workspace.preview().unwrap().generated;
    workspace
        .apply_edit(
            None,
            Edit::Move {
                item: Item::Project {
                    project: "Video".into(),
                },
                position: 1,
            },
        )
        .unwrap();
    workspace
        .apply_edit(
            None,
            Edit::MoveDomain {
                project: "Series".into(),
                site: second.into(),
                position: 1,
            },
        )
        .unwrap();
    let preview = workspace.preview().unwrap();
    assert_eq!(preview.generated, original);
    let model = preview.model;
    assert_eq!(model.projects[0].name, "Video");
    assert!(model.projects[0].domain_order.is_empty());
    assert_eq!(
        model.project("Series").unwrap().domain_order,
        [model.sites[1].id.clone(), model.sites[0].id.clone()]
    );

    let review = || Item::Route {
        site: shared.into(),
        matcher: model.sites[0].routes[2].matcher,
        pattern: "/review".into(),
    };
    assert!(workspace
        .apply_edit(
            None,
            Edit::MoveProjectRoute {
                route: review(),
                position: 3
            }
        )
        .is_err());
    assert_eq!(workspace.load().unwrap().revision, model.revision);
    workspace
        .apply_edit(
            None,
            Edit::MoveProjectRoute {
                route: review(),
                position: 1,
            },
        )
        .unwrap();
    let reordered = workspace.load().unwrap();
    assert_eq!(
        reordered.sites[0]
            .routes
            .iter()
            .map(|route| route.pattern.as_str())
            .collect::<Vec<_>>(),
        ["/review", "/video", "/episodes"]
    );
}

#[test]
fn projects_are_required_and_deleting_one_preserves_shared_domains() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = model_workspace(directory.path());
    let shared = "shared.example.test";
    let exclusive = "exclusive.example.test";
    for name in ["Owner", "Peer"] {
        workspace
            .apply_edit(
                None,
                Edit::PutProject {
                    project: None,
                    name: name.into(),
                },
            )
            .unwrap();
    }
    let put_site = |name, project: Option<&str>| Edit::PutSite {
        site: site(name, true, vec!["add_header X-Shared yes;".into()]),
        project: project.map(str::to_owned),
        previous: None,
        create_only: true,
    };
    assert!(workspace
        .apply_edit(None, put_site(exclusive, None))
        .unwrap_err()
        .to_string()
        .contains("project is required"));
    workspace
        .apply_edit(None, put_site(exclusive, Some("Owner")))
        .unwrap();
    workspace
        .apply_edit(None, put_site(shared, Some("Owner")))
        .unwrap();

    let put_route = |site: &str, path, project: Option<&str>, create_only| Edit::PutRoute {
        site: site.into(),
        new_site_port: Some(8081),
        project: project.map(str::to_owned),
        route: route(path, true),
        previous: None,
        create_only,
    };
    for domain in [shared, "new.example.test"] {
        assert!(workspace
            .apply_edit(None, put_route(domain, "/owner", None, true))
            .unwrap_err()
            .to_string()
            .contains("project is required"));
    }
    workspace
        .apply_edit(None, put_route(shared, "/owner", Some("Owner"), true))
        .unwrap();
    workspace
        .apply_edit(None, put_route(shared, "/peer", Some("Peer"), true))
        .unwrap();
    workspace
        .apply_edit(None, put_route(shared, "/peer", None, false))
        .unwrap();
    let before = workspace.load().unwrap();
    let peer_id = before.project("Peer").unwrap().id.clone();
    assert_eq!(
        before.site(shared).unwrap().routes[1].project_id,
        peer_id.clone()
    );

    workspace
        .apply_edit(
            None,
            Edit::Enable {
                item: Item::Project {
                    project: "Owner".into(),
                },
                enabled: false,
            },
        )
        .unwrap();
    let disabled = workspace.preview().unwrap().generated;
    assert!(disabled.contains(exclusive));
    assert!(!disabled.contains("/owner"));
    assert!(disabled.contains("/peer"));

    workspace
        .apply_edit(
            None,
            Edit::Delete {
                item: Item::Project {
                    project: "Owner".into(),
                },
            },
        )
        .unwrap();
    let after = workspace.preview().unwrap();
    assert!(after.model.project("Owner").is_err());
    assert!(after.model.site(exclusive).is_err());
    let surviving = after.model.site(shared).unwrap();
    assert_eq!(surviving.project_id, peer_id);
    assert_eq!(surviving.routes.len(), 1);
    assert_eq!(surviving.routes[0].pattern, "/peer");
    assert!(after.generated.contains("add_header X-Shared yes;"));
    assert!(after.generated.contains("/peer"));
    assert!(!after.generated.contains("/owner"));
}
