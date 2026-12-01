use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
use ngxswap_lib::{lifecycle::Item, model::RouteMatch};

#[derive(Parser)]
#[command(version, about = "Manage local Nginx configuration")]
pub(super) struct Arguments {
    /// Print structured results.
    #[arg(long, global = true)]
    pub(super) json: bool,

    #[command(subcommand)]
    pub(super) command: Command,
}

#[derive(Subcommand)]
pub(super) enum Command {
    /// Check the Nginx executable and workspace files.
    Doctor,
    /// Manage projects.
    Projects {
        #[command(subcommand)]
        command: ProjectCommand,
    },
    /// List or configure sites.
    Sites {
        #[command(subcommand)]
        command: SiteCommand,
    },
    /// List or configure routes.
    Routes {
        #[command(subcommand)]
        command: RouteCommand,
    },
    /// List, create, edit or delete proxy target presets.
    Presets {
        #[command(subcommand)]
        command: PresetCommand,
    },
    /// Manage HTTP upstream groups.
    Upstreams {
        #[command(subcommand)]
        command: UpstreamCommand,
    },
    /// Read the managed instance's recent error log.
    Logs {
        #[arg(long, default_value_t = 100)]
        lines: usize,
    },
    /// Use or install an Nginx executable.
    Nginx {
        #[command(subcommand)]
        command: NginxCommand,
    },
    /// Install the bundled ngxswap command into a local bin directory.
    InstallCli {
        #[arg(long)]
        directory: Option<PathBuf>,
    },
    /// Show the current generated configuration.
    Preview,
    /// Render and validate the current model with nginx -t.
    Validate,
    /// Show the managed Nginx instance's status.
    Status,
    /// Start NgxSwap's Nginx instance.
    Start,
    /// Gracefully stop the managed Nginx instance.
    Stop,
    /// Reload the current configuration and its certificate files.
    Reload,
}

#[derive(Subcommand)]
pub(super) enum ProjectCommand {
    List,
    Set {
        #[arg(long)]
        name: String,
        #[arg(long)]
        rename_from: Option<String>,
    },
    /// Change the project's position in the sidebar.
    Move {
        #[command(flatten)]
        project: SiteName,
        #[arg(long)]
        position: usize,
    },
    /// Change a domain's display order within a project.
    MoveDomain {
        #[arg(long)]
        name: String,
        #[arg(long)]
        domain: String,
        #[arg(long)]
        position: usize,
    },
    Enable(SiteName),
    Disable(SiteName),
    /// Delete the project, its routes, and its exclusive sites.
    Delete(SiteName),
}

#[derive(Subcommand)]
pub(super) enum SiteCommand {
    List,
    /// Create or replace site settings, keeping its existing routes.
    Set {
        #[arg(long)]
        name: String,
        /// The owning project. Required when creating a site.
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        rename_from: Option<String>,
        #[arg(long, conflicts_with = "listen", required_unless_present = "listen")]
        port: Option<u16>,
        /// Additional server_name. Repeat for each alias.
        #[arg(long)]
        alias: Vec<String>,
        /// Listener such as "8443 ssl" or "127.0.0.1:8080". Repeat for each.
        #[arg(long)]
        listen: Vec<String>,
        #[arg(long, requires = "tls_key")]
        tls_certificate: Option<String>,
        #[arg(long, requires = "tls_certificate")]
        tls_key: Option<String>,
        /// Nested Nginx configuration fragment with explicit delimiters.
        #[arg(long, default_value = "")]
        advanced: String,
        #[arg(long)]
        disabled: bool,
        /// Additional Nginx directive. Repeat for multiple directives.
        #[arg(long)]
        directive: Vec<String>,
    },
    Delete(SiteName),
    Enable(SiteName),
    Disable(SiteName),
    Move {
        #[command(flatten)]
        site: SiteName,
        #[arg(long)]
        position: usize,
    },
}

#[derive(Args)]
pub(super) struct SiteName {
    #[arg(long)]
    pub(super) name: String,
}

#[derive(Args)]
pub(super) struct RouteSelector {
    #[arg(long)]
    site: String,
    #[arg(long)]
    pattern: String,
    #[arg(long, default_value = "prefix")]
    matcher: RouteMatch,
}

impl RouteSelector {
    pub(super) fn item(self) -> Item {
        Item::Route {
            site: self.site,
            matcher: self.matcher,
            pattern: self.pattern,
        }
    }
}

#[derive(Subcommand)]
pub(super) enum PresetCommand {
    List,
    Set {
        #[arg(long)]
        name: String,
        #[arg(long)]
        target: String,
        #[arg(long)]
        rename_from: Option<String>,
    },
    Delete(SiteName),
}

#[derive(Subcommand)]
pub(super) enum RouteCommand {
    List {
        #[arg(long, required_unless_present = "project")]
        site: Option<String>,
        #[arg(long)]
        project: Option<String>,
    },
    /// Create or replace a route identified by its matcher and pattern.
    Set {
        #[arg(long)]
        site: String,
        /// The owning project. Required when creating a route.
        #[arg(long)]
        project: Option<String>,
        /// Listener for a new domain. Defaults to 80 when a project is specified.
        #[arg(long)]
        port: Option<u16>,
        #[arg(long)]
        pattern: String,
        #[arg(long, default_value = "prefix")]
        matcher: RouteMatch,
        #[arg(long)]
        target: String,
        #[arg(long)]
        from_pattern: Option<String>,
        #[arg(long)]
        from_matcher: Option<RouteMatch>,
        /// Nested Nginx configuration fragment with explicit delimiters.
        #[arg(long, default_value = "")]
        advanced: String,
        #[arg(long)]
        disabled: bool,
        /// Additional Nginx directive. Repeat for multiple directives.
        #[arg(long)]
        directive: Vec<String>,
    },
    Delete(RouteSelector),
    Enable(RouteSelector),
    Disable(RouteSelector),
    Move {
        #[command(flatten)]
        route: RouteSelector,
        #[arg(long)]
        position: usize,
        /// Count only routes in the same project.
        #[arg(long)]
        within_project: bool,
    },
    /// Change only the proxy target, preserving the other route settings.
    Target {
        #[command(flatten)]
        route: RouteSelector,
        #[arg(long, conflicts_with = "preset", required_unless_present = "preset")]
        url: Option<String>,
        #[arg(long)]
        preset: Option<String>,
    },
}

#[derive(Subcommand)]
pub(super) enum UpstreamCommand {
    List,
    Set {
        #[arg(long)]
        name: String,
        #[arg(long, required = true)]
        server: Vec<String>,
        #[arg(long)]
        rename_from: Option<String>,
        #[arg(long, default_value = "")]
        advanced: String,
    },
    Delete(SiteName),
}

#[derive(Subcommand)]
pub(super) enum NginxCommand {
    Use {
        #[arg(long)]
        path: PathBuf,
    },
    Install,
}
