use std::{io, process::ExitCode};

use clap::Parser;
use ngxswap_lib::{
    lifecycle::{Edit, Item, RouteKey, Target},
    model::{Preset, Route, Site, Tls},
    nginx::{detect_installation, DetectedFile},
    workspace::Workspace,
};
use serde::Serialize;

#[path = "ngxswap/commands.rs"]
mod commands;
#[path = "ngxswap/features.rs"]
mod features;

use commands::{Arguments, Command, PresetCommand, RouteCommand, SiteCommand, SiteName};

fn main() -> ExitCode {
    let args = Arguments::parse();
    match run(args.command, args.json) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if args.json {
                eprintln!("{}", serde_json::json!({ "error": error.to_string() }));
            } else {
                eprintln!("ngxswap: {error}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run(command: Command, json: bool) -> io::Result<()> {
    let workspace = Workspace::local()?;
    match command {
        Command::Doctor => {
            let installation = detect_installation()?;
            if json {
                print_json(&installation)?;
            } else {
                print_file("Nginx", &installation.executable);
                print_file("NgxSwap data", &installation.model);
                print_file("Generated config", &installation.main_config);
            }
        }
        Command::Projects { command } => {
            features::projects(&workspace, command, json)?;
        }
        Command::Sites {
            command: SiteCommand::List,
        } => {
            let model = workspace.load()?;
            if json {
                print_json(&model.sites)?;
            } else {
                for site in model.sites {
                    let listen = if site.listen.is_empty() {
                        site.port.to_string()
                    } else {
                        site.listen.join(", ")
                    };
                    println!("{}\t{}\t{}", site.name, listen, status(site.enabled));
                }
            }
        }
        Command::Sites {
            command:
                SiteCommand::Set {
                    name,
                    project,
                    rename_from,
                    port,
                    alias,
                    listen,
                    tls_certificate,
                    tls_key,
                    advanced,
                    disabled,
                    directive,
                },
        } => {
            let revision = workspace.apply_edit(
                None,
                Edit::PutSite {
                    site: Site {
                        id: String::new(),
                        project_id: String::new(),
                        name,
                        port: port.unwrap_or_default(),
                        aliases: alias,
                        listen,
                        tls: tls_certificate
                            .zip(tls_key)
                            .map(|(certificate, key)| Tls { certificate, key }),
                        advanced,
                        enabled: !disabled,
                        directives: directive,
                        routes: Vec::new(),
                    },
                    project,
                    previous: rename_from,
                    create_only: false,
                },
            )?;
            print_revision(revision, json)?;
        }
        Command::Routes {
            command: RouteCommand::List { site, project },
        } => {
            let model = workspace.load()?;
            if let Some(name) = project {
                let project = model.project(&name)?;
                let sites = match site {
                    Some(name) => vec![model.site(&name)?],
                    None => model.sites.iter().collect(),
                };
                let groups = sites.into_iter().filter_map(|site| {
                    let routes: Vec<_> = site
                        .routes
                        .iter()
                        .filter(|route| route.project_id == project.id)
                        .collect();
                    (!routes.is_empty()).then_some((site, routes))
                });
                if json {
                    let groups: Vec<_> = groups.map(|(site, routes)|
                        serde_json::json!({ "domain": site.name, "domain_enabled": site.enabled, "routes": routes })
                    ).collect();
                    print_json(&groups)?;
                } else {
                    for (site, routes) in groups {
                        for route in routes {
                            println!(
                                "{}\t{}{}\t{}\t{}",
                                site.name,
                                route.matcher.modifier(),
                                route.pattern,
                                route.target,
                                status(site.enabled && project.enabled && route.enabled)
                            );
                        }
                    }
                }
            } else if let Some(name) = site {
                let site = model.site(&name)?;
                if json {
                    print_json(&site.routes)?;
                } else {
                    for route in &site.routes {
                        println!(
                            "{}{}\t{}\t{}",
                            route.matcher.modifier(),
                            route.pattern,
                            route.target,
                            status(route.enabled)
                        );
                    }
                }
            }
        }
        Command::Routes {
            command:
                RouteCommand::Set {
                    site,
                    project,
                    port,
                    pattern,
                    matcher,
                    target,
                    from_pattern,
                    from_matcher,
                    advanced,
                    disabled,
                    directive,
                },
        } => {
            let previous = if from_pattern.is_some() || from_matcher.is_some() {
                Some(RouteKey {
                    matcher: from_matcher.unwrap_or(matcher),
                    pattern: from_pattern.unwrap_or_else(|| pattern.clone()),
                })
            } else {
                None
            };
            let revision = workspace.apply_edit(
                None,
                Edit::PutRoute {
                    site,
                    new_site_port: port.or_else(|| project.as_ref().map(|_| 80)),
                    project,
                    route: Route {
                        id: String::new(),
                        project_id: String::new(),
                        advanced,
                        matcher,
                        pattern,
                        target,
                        enabled: !disabled,
                        directives: directive,
                    },
                    previous,
                    create_only: false,
                },
            )?;
            print_revision(revision, json)?;
        }
        Command::Sites {
            command: SiteCommand::Delete(SiteName { name }),
        } => {
            print_revision(
                workspace.apply_edit(
                    None,
                    Edit::Delete {
                        item: Item::Site { site: name },
                    },
                )?,
                json,
            )?;
        }
        Command::Sites {
            command: SiteCommand::Enable(SiteName { name }),
        } => {
            print_revision(
                workspace.apply_edit(
                    None,
                    Edit::Enable {
                        item: Item::Site { site: name },
                        enabled: true,
                    },
                )?,
                json,
            )?;
        }
        Command::Sites {
            command: SiteCommand::Disable(SiteName { name }),
        } => {
            print_revision(
                workspace.apply_edit(
                    None,
                    Edit::Enable {
                        item: Item::Site { site: name },
                        enabled: false,
                    },
                )?,
                json,
            )?;
        }
        Command::Routes {
            command: RouteCommand::Delete(route),
        } => {
            print_revision(
                workspace.apply_edit(None, Edit::Delete { item: route.item() })?,
                json,
            )?;
        }
        Command::Routes {
            command: RouteCommand::Enable(route),
        } => {
            print_revision(
                workspace.apply_edit(
                    None,
                    Edit::Enable {
                        item: route.item(),
                        enabled: true,
                    },
                )?,
                json,
            )?;
        }
        Command::Routes {
            command: RouteCommand::Disable(route),
        } => {
            print_revision(
                workspace.apply_edit(
                    None,
                    Edit::Enable {
                        item: route.item(),
                        enabled: false,
                    },
                )?,
                json,
            )?;
        }
        Command::Routes {
            command: RouteCommand::Target { route, url, preset },
        } => {
            let target = match (url, preset) {
                (Some(url), None) => Target::Url { url },
                (None, Some(name)) => Target::Preset { name },
                _ => return Err(io::Error::other("Specify either --url or --preset")),
            };
            print_revision(
                workspace.apply_edit(
                    None,
                    Edit::Target {
                        route: route.item(),
                        target,
                    },
                )?,
                json,
            )?;
        }
        Command::Presets {
            command: PresetCommand::List,
        } => {
            let model = workspace.load()?;
            if json {
                print_json(&model.presets)?;
            } else {
                for preset in model.presets {
                    println!("{}\t{}", preset.name, preset.target);
                }
            }
        }
        Command::Presets {
            command:
                PresetCommand::Set {
                    name,
                    target,
                    rename_from,
                },
        } => {
            print_revision(
                workspace.apply_edit(
                    None,
                    Edit::PutPreset {
                        preset: Preset {
                            id: String::new(),
                            name,
                            target,
                        },
                        previous: rename_from,
                        create_only: false,
                    },
                )?,
                json,
            )?;
        }
        Command::Presets {
            command: PresetCommand::Delete(SiteName { name }),
        } => {
            print_revision(
                workspace.apply_edit(
                    None,
                    Edit::Delete {
                        item: Item::Preset { name },
                    },
                )?,
                json,
            )?;
        }
        Command::Sites {
            command: SiteCommand::Move { site, position },
        } => {
            features::move_item(&workspace, Item::Site { site: site.name }, position, json)?;
        }
        Command::Routes {
            command:
                RouteCommand::Move {
                    route,
                    position,
                    within_project,
                },
        } => {
            let route = route.item();
            let edit = if within_project {
                Edit::MoveProjectRoute { route, position }
            } else {
                Edit::Move {
                    item: route,
                    position,
                }
            };
            print_revision(workspace.apply_edit(None, edit)?, json)?;
        }
        Command::Upstreams { command } => features::upstreams(&workspace, command, json)?,
        Command::Logs { lines } => features::logs(&workspace, lines, json)?,
        Command::Nginx { command } => features::nginx(&workspace, command, json)?,
        Command::InstallCli { directory } => features::install_cli(directory, json)?,
        Command::Preview => {
            let preview = workspace.preview()?;
            if json {
                print_json(&preview)?;
            } else {
                print!("{}", preview.generated);
            }
        }
        Command::Validate => {
            let result = workspace.validate(None)?;
            if json {
                print_json(&result)?;
            } else {
                println!("{}", result.output);
            }
        }
        Command::Status => {
            let state = workspace.service_status(None)?;
            print_service_status(state.pid, json)?;
        }
        Command::Start => {
            let state = workspace.start(None)?;
            print_service_status(state.pid, json)?;
        }
        Command::Stop => {
            let state = workspace.stop(None)?;
            print_service_status(state.pid, json)?;
        }
        Command::Reload => {
            let state = workspace.reload()?;
            print_service_status(state.pid, json)?;
        }
    }
    Ok(())
}

fn print_service_status(pid: Option<u32>, json: bool) -> io::Result<()> {
    if json {
        print_json(&serde_json::json!({ "pid": pid }))
    } else {
        match pid {
            Some(pid) => println!("Nginx is running (PID {pid})"),
            None => println!("Nginx is stopped"),
        }
        Ok(())
    }
}

fn print_json(value: &impl Serialize) -> io::Result<()> {
    println!(
        "{}",
        serde_json::to_string(value).map_err(io::Error::other)?
    );
    Ok(())
}

fn print_revision(revision: u64, json: bool) -> io::Result<()> {
    if json {
        print_json(&serde_json::json!({ "revision": revision }))?;
    } else {
        println!("Saved configuration revision {revision}");
    }
    Ok(())
}

fn print_file(label: &str, file: &DetectedFile) {
    let status = if file.found { "found" } else { "missing" };
    println!("{label}: {status} ({})", file.path.display());
}

fn status(enabled: bool) -> &'static str {
    if enabled {
        "enabled"
    } else {
        "disabled"
    }
}
