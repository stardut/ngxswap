use std::{io, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::advanced;

pub const VERSION: u32 = 2;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Configuration {
    pub version: u32,
    pub revision: u64,
    pub sites: Vec<Site>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub presets: Vec<Preset>,
    #[serde(default)]
    pub upstreams: Vec<Upstream>,
}

impl Default for Configuration {
    fn default() -> Self {
        Self {
            version: VERSION,
            revision: 0,
            sites: Vec::new(),
            projects: Vec::new(),
            presets: Vec::new(),
            upstreams: Vec::new(),
        }
    }
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub domain_order: Vec<String>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Site {
    #[serde(default)]
    pub id: String,
    pub project_id: String,
    pub name: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub listen: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls: Option<Tls>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub advanced: String,
    pub enabled: bool,
    pub directives: Vec<String>,
    pub routes: Vec<Route>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Route {
    #[serde(default)]
    pub id: String,
    pub project_id: String,
    pub matcher: RouteMatch,
    pub pattern: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub advanced: String,
    pub enabled: bool,
    pub directives: Vec<String>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub target: String,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Tls {
    pub certificate: String,
    pub key: String,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Upstream {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub servers: Vec<String>,
    #[serde(default)]
    pub advanced: String,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RouteMatch {
    Prefix,
    PreferredPrefix,
    Exact,
    Regex,
    RegexIgnoreCase,
}

impl RouteMatch {
    pub fn modifier(self) -> &'static str {
        match self {
            Self::Prefix => "",
            Self::PreferredPrefix => "^~ ",
            Self::Exact => "= ",
            Self::Regex => "~ ",
            Self::RegexIgnoreCase => "~* ",
        }
    }

    fn location_type(self) -> Self {
        match self {
            Self::PreferredPrefix => Self::Prefix,
            matcher => matcher,
        }
    }

    fn is_regex(self) -> bool {
        matches!(self, Self::Regex | Self::RegexIgnoreCase)
    }
}

impl FromStr for RouteMatch {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "prefix" => Ok(Self::Prefix),
            "preferred-prefix" => Ok(Self::PreferredPrefix),
            "exact" => Ok(Self::Exact),
            "regex" => Ok(Self::Regex),
            "regex-ignore-case" => Ok(Self::RegexIgnoreCase),
            _ => Err("expected prefix, preferred-prefix, exact, regex, or regex-ignore-case"),
        }
    }
}

impl Configuration {
    pub fn fill_legacy_ids(&mut self) {
        for site in &mut self.sites {
            if site.id.is_empty() {
                site.id = format!("site:{}", site.name.to_ascii_lowercase());
            }
            for route in &mut site.routes {
                if route.id.is_empty() {
                    route.id = format!(
                        "{}:route:{}{}",
                        site.id,
                        route.matcher.modifier(),
                        route.pattern
                    );
                }
            }
        }
        for upstream in &mut self.upstreams {
            if upstream.id.is_empty() {
                upstream.id = format!("upstream:{}", upstream.name.to_ascii_lowercase());
            }
        }
        for preset in &mut self.presets {
            if preset.id.is_empty() {
                preset.id = format!("preset:{}", preset.name);
            }
        }
    }

    pub fn validate(&self) -> io::Result<()> {
        if self.version != VERSION {
            return Err(invalid(format!(
                "Unsupported configuration version {}",
                self.version
            )));
        }

        for (index, project) in self.projects.iter().enumerate() {
            if project.id.is_empty()
                || project.name.trim().is_empty()
                || project.name.trim() != project.name
                || project.name.chars().any(char::is_control)
                || self.projects[..index].iter().any(|other| {
                    other.id == project.id || other.name.eq_ignore_ascii_case(&project.name)
                })
            {
                return Err(invalid(format!(
                    "Invalid or duplicate project: {}",
                    project.name
                )));
            }
        }

        for (index, preset) in self.presets.iter().enumerate() {
            if preset.name.trim().is_empty()
                || preset.name.trim() != preset.name
                || preset.name.chars().any(char::is_control)
                || self.presets[..index]
                    .iter()
                    .any(|other| other.name == preset.name || other.id == preset.id)
            {
                return Err(invalid(format!(
                    "Invalid or duplicate preset: {}",
                    preset.name
                )));
            }
            validate_target(&preset.target, false)?;
        }

        for (index, upstream) in self.upstreams.iter().enumerate() {
            advanced::validate_upstream(upstream)?;
            if self.upstreams[..index].iter().any(|other| {
                other.id == upstream.id || other.name.eq_ignore_ascii_case(&upstream.name)
            }) {
                return Err(invalid(format!("Duplicate upstream: {}", upstream.name)));
            }
        }

        for (index, site) in self.sites.iter().enumerate() {
            advanced::validate_site(site)?;
            if self.sites[..index]
                .iter()
                .any(|other| other.name.eq_ignore_ascii_case(&site.name) || other.id == site.id)
            {
                return Err(invalid(format!("Duplicate site: {}", site.name)));
            }
            if !self
                .projects
                .iter()
                .any(|project| project.id == site.project_id)
            {
                return Err(invalid(format!(
                    "Unknown project for site {}: {}",
                    site.name, site.project_id
                )));
            }
            validate_directives(&site.directives)?;
            for (route_index, route) in site.routes.iter().enumerate() {
                route.validate()?;
                if !self
                    .projects
                    .iter()
                    .any(|project| project.id == route.project_id)
                {
                    return Err(invalid(format!(
                        "Unknown project for {}{}: {}",
                        site.name, route.pattern, route.project_id
                    )));
                }
                if let Some(other) = site.routes[..route_index]
                    .iter()
                    .find(|other| route.conflicts_with(other) || other.id == route.id)
                {
                    return Err(self.route_conflict(&site.name, other));
                }
            }
        }
        Ok(())
    }

    pub fn project(&self, selector: &str) -> io::Result<&Project> {
        self.projects
            .iter()
            .find(|project| project.id == selector)
            .or_else(|| {
                self.projects
                    .iter()
                    .find(|project| project.name.eq_ignore_ascii_case(selector))
            })
            .ok_or_else(|| invalid(format!("Project not found: {selector}")))
    }

    pub(crate) fn route_conflict(&self, domain: &str, route: &Route) -> io::Error {
        let owner = self
            .projects
            .iter()
            .find(|project| project.id == route.project_id)
            .map_or(route.project_id.as_str(), |project| project.name.as_str());
        invalid(format!(
            "域名 {domain} 的匹配规则 {}{} 已配置在「{owner}」",
            route.matcher.modifier(),
            route.pattern
        ))
    }

    pub fn site(&self, name: &str) -> io::Result<&Site> {
        self.sites
            .iter()
            .find(|site| site.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| invalid(format!("Site not found: {name}")))
    }
}

impl Route {
    fn conflicts_with(&self, other: &Self) -> bool {
        self.same_location(other.matcher, &other.pattern)
    }

    pub(crate) fn same_location(&self, matcher: RouteMatch, pattern: &str) -> bool {
        if self.matcher.location_type() != matcher.location_type() {
            return false;
        }
        if cfg!(target_os = "macos") && !self.matcher.is_regex() {
            self.pattern.eq_ignore_ascii_case(pattern)
        } else {
            self.pattern == pattern
        }
    }

    fn validate(&self) -> io::Result<()> {
        let regex = self.matcher.is_regex();
        if self.pattern.is_empty()
            || self.pattern.chars().any(char::is_control)
            || (!regex && !self.pattern.starts_with('/'))
        {
            return Err(invalid(
                "Route patterns must be nonempty, and literal paths must start with /",
            ));
        }

        validate_target(&self.target, regex)?;
        validate_directives(&self.directives)?;
        advanced::validate_fragment(&self.advanced, &["listen", "server_name"], &["proxy_pass"])
    }
}

fn validate_target(raw: &str, regex: bool) -> io::Result<()> {
    let target = url::Url::parse(raw).map_err(|_| invalid("Invalid proxy target URL"))?;
    if !(raw.starts_with("http://") || raw.starts_with("https://"))
        || target.host_str().is_none()
        || !target.username().is_empty()
        || target.password().is_some()
        || target.fragment().is_some()
        || raw
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "\\\"${};".contains(c))
    {
        return Err(invalid(
            "Proxy targets must be static HTTP or HTTPS URLs without credentials or fragments",
        ));
    }
    if regex
        && raw
            .split_once("://")
            .is_some_and(|(_, host)| host.contains(['/', '?']))
    {
        return Err(invalid(
            "Proxy targets for regex locations must omit the URI",
        ));
    }
    Ok(())
}

fn validate_directives(directives: &[String]) -> io::Result<()> {
    for line in directives {
        let body = line.trim();
        let body = body.strip_suffix(';').unwrap_or(body);
        let name = body.split_whitespace().next().unwrap_or("");
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            || matches!(
                name,
                "include"
                    | "listen"
                    | "server_name"
                    | "location"
                    | "proxy_pass"
                    | "ssl_certificate"
                    | "ssl_certificate_key"
            )
            || line.chars().any(char::is_control)
            || !is_single_directive(body)
        {
            return Err(invalid(format!(
                "Expected one additional Nginx directive: {line}"
            )));
        }
    }
    Ok(())
}

fn is_single_directive(body: &str) -> bool {
    let mut quote = None;
    let mut characters = body.chars();
    let mut word_start = true;
    while let Some(character) = characters.next() {
        match (quote, character) {
            (Some(_), '\\') => {
                if characters.next().is_none() {
                    return false;
                }
            }
            (Some(delimiter), character) if character == delimiter => quote = None,
            (None, '\'' | '"') if word_start => {
                quote = Some(character);
                word_start = false;
            }
            (None, ';' | '{' | '}' | '#' | '\\' | '\'' | '"') => return false,
            (None, character) => word_start = character == ' ',
            _ => {}
        }
    }
    quote.is_none()
}

pub fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}
