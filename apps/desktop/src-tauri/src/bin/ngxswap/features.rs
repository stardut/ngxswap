use std::{io, path::PathBuf};

use ngxswap_lib::{
    distribution,
    lifecycle::{Edit, Item},
    model::Upstream,
    nginx,
    workspace::Workspace,
};

use super::{
    commands::{NginxCommand, ProjectCommand, SiteName, UpstreamCommand},
    print_json, print_revision,
};

pub(super) fn projects(
    workspace: &Workspace,
    command: ProjectCommand,
    json: bool,
) -> io::Result<()> {
    let edit = match command {
        ProjectCommand::List => {
            let model = workspace.load()?;
            if json {
                print_json(&model.projects)?;
            } else {
                for project in model.projects {
                    println!(
                        "{}\t{}\t{}",
                        project.name,
                        super::status(project.enabled),
                        project.id
                    );
                }
            }
            return Ok(());
        }
        ProjectCommand::Set { name, rename_from } => Edit::PutProject {
            project: rename_from,
            name,
        },
        ProjectCommand::Move {
            project: SiteName { name },
            position,
        } => Edit::Move {
            item: Item::Project { project: name },
            position,
        },
        ProjectCommand::MoveDomain {
            name,
            domain,
            position,
        } => Edit::MoveDomain {
            project: name,
            site: domain,
            position,
        },
        ProjectCommand::Enable(SiteName { name }) => Edit::Enable {
            item: Item::Project { project: name },
            enabled: true,
        },
        ProjectCommand::Disable(SiteName { name }) => Edit::Enable {
            item: Item::Project { project: name },
            enabled: false,
        },
        ProjectCommand::Delete(SiteName { name }) => Edit::Delete {
            item: Item::Project { project: name },
        },
    };
    print_revision(workspace.apply_edit(None, edit)?, json)
}

pub(super) fn move_item(
    workspace: &Workspace,
    item: Item,
    position: usize,
    json: bool,
) -> io::Result<()> {
    print_revision(
        workspace.apply_edit(None, Edit::Move { item, position })?,
        json,
    )
}

pub(super) fn upstreams(
    workspace: &Workspace,
    command: UpstreamCommand,
    json: bool,
) -> io::Result<()> {
    match command {
        UpstreamCommand::List => {
            let model = workspace.load()?;
            if json {
                print_json(&model.upstreams)?;
            } else {
                for group in model.upstreams {
                    println!("{}\t{}", group.name, group.servers.join(", "));
                }
            }
        }
        UpstreamCommand::Set {
            name,
            server,
            rename_from,
            advanced,
        } => {
            print_revision(
                workspace.apply_edit(
                    None,
                    Edit::PutUpstream {
                        upstream: Upstream {
                            id: String::new(),
                            name,
                            servers: server,
                            advanced,
                        },
                        previous: rename_from,
                        create_only: false,
                    },
                )?,
                json,
            )?;
        }
        UpstreamCommand::Delete(SiteName { name }) => {
            print_revision(
                workspace.apply_edit(
                    None,
                    Edit::Delete {
                        item: Item::Upstream { name },
                    },
                )?,
                json,
            )?;
        }
    }
    Ok(())
}

pub(super) fn logs(workspace: &Workspace, lines: usize, json: bool) -> io::Result<()> {
    let log = workspace.error_logs(lines)?;
    if json {
        print_json(&log)?;
    } else if !log.text.is_empty() {
        println!("{}", log.text);
    }
    Ok(())
}

pub(super) fn nginx(workspace: &Workspace, command: NginxCommand, json: bool) -> io::Result<()> {
    let executable = match command {
        NginxCommand::Use { path } => path,
        NginxCommand::Install => nginx::install_homebrew_nginx()?,
    };
    workspace.select_nginx(&executable)?;
    if json {
        print_json(&serde_json::json!({ "path": executable }))?;
    } else {
        println!("Using {}", executable.display());
    }
    Ok(())
}

pub(super) fn install_cli(directory: Option<PathBuf>, json: bool) -> io::Result<()> {
    let path = distribution::install_cli(directory)?;
    if json {
        print_json(&serde_json::json!({ "path": path }))?;
    } else {
        println!("Installed {}", path.display());
    }
    Ok(())
}
