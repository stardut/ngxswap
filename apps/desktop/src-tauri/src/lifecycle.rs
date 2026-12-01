use std::io;

use serde::{Deserialize, Serialize};

use crate::model::{invalid, Configuration, Preset, Project, Route, RouteMatch, Site, Upstream};

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Item {
    Project {
        project: String,
    },
    Site {
        site: String,
    },
    Route {
        site: String,
        matcher: RouteMatch,
        pattern: String,
    },
    Preset {
        name: String,
    },
    Upstream {
        name: String,
    },
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Edit {
    PutProject {
        project: Option<String>,
        name: String,
    },
    PutSite {
        site: Site,
        project: Option<String>,
        previous: Option<String>,
        create_only: bool,
    },
    PutRoute {
        site: String,
        new_site_port: Option<u16>,
        project: Option<String>,
        route: Route,
        previous: Option<RouteKey>,
        create_only: bool,
    },
    PutPreset {
        preset: Preset,
        previous: Option<String>,
        create_only: bool,
    },
    PutUpstream {
        upstream: Upstream,
        previous: Option<String>,
        create_only: bool,
    },
    Move {
        item: Item,
        position: usize,
    },
    MoveDomain {
        project: String,
        site: String,
        position: usize,
    },
    MoveProjectRoute {
        route: Item,
        position: usize,
    },
    Delete {
        item: Item,
    },
    Enable {
        item: Item,
        enabled: bool,
    },
    Target {
        route: Item,
        target: Target,
    },
}

#[derive(Deserialize)]
pub struct RouteKey {
    pub matcher: RouteMatch,
    pub pattern: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    Url { url: String },
    Preset { name: String },
}

pub fn edit(model: &mut Configuration, edit: Edit) -> io::Result<()> {
    match edit {
        Edit::PutProject { project, name } => {
            if let Some(selector) = project {
                let id = model.project(&selector)?.id.clone();
                let index = find_index(&model.projects, |item| item.id == id)?;
                model.projects[index].name = name;
            } else {
                model.projects.push(Project {
                    id: new_id(),
                    name,
                    enabled: true,
                    domain_order: Vec::new(),
                });
            }
        }
        Edit::PutSite {
            mut site,
            project,
            previous,
            create_only,
        } => {
            let index = index_for_write(
                &model.sites,
                previous.as_ref(),
                &site.name,
                create_only,
                same_site,
            )?;
            site.project_id = match (index, project) {
                (Some(index), None) => model.sites[index].project_id.clone(),
                (Some(index), Some(project)) => {
                    let owner = &model.project(&project)?.id;
                    if owner != &model.sites[index].project_id {
                        return Err(invalid("The site already belongs to another project"));
                    }
                    owner.clone()
                }
                (None, Some(project)) => model.project(&project)?.id.clone(),
                (None, None) => return Err(invalid("A project is required to create a site")),
            };
            site.id = index.map_or_else(new_id, |index| model.sites[index].id.clone());
            site.routes = index.map_or_else(Vec::new, |index| {
                std::mem::take(&mut model.sites[index].routes)
            });
            put(&mut model.sites, index, site);
        }
        Edit::PutRoute {
            site,
            new_site_port,
            project,
            mut route,
            previous,
            create_only,
        } => {
            let project_id = project
                .map(|selector| model.project(&selector).map(|project| project.id.clone()))
                .transpose()?;
            if !model.sites.iter().any(|value| same_site(value, &site)) {
                let port =
                    new_site_port.ok_or_else(|| invalid(format!("Site not found: {site}")))?;
                model.sites.push(Site {
                    id: new_id(),
                    project_id: project_id
                        .clone()
                        .ok_or_else(|| invalid("A project is required to create a route"))?,
                    name: site.clone(),
                    port,
                    aliases: Vec::new(),
                    listen: Vec::new(),
                    tls: None,
                    advanced: String::new(),
                    enabled: true,
                    directives: Vec::new(),
                    routes: Vec::new(),
                });
            }
            let routes = &model.site(&site)?.routes;
            let key = RouteKey {
                matcher: route.matcher,
                pattern: route.pattern.clone(),
            };
            let index = index_for_write(routes, previous.as_ref(), &key, false, same_route)?;
            if let Some(existing) = index.map(|index| &routes[index]) {
                if create_only
                    || (project_id.is_some() && project_id.as_ref() != Some(&existing.project_id))
                {
                    return Err(model.route_conflict(&site, existing));
                }
            }
            if let Some((_, conflict)) = routes.iter().enumerate().find(|(position, existing)| {
                Some(*position) != index && existing.same_location(route.matcher, &route.pattern)
            }) {
                return Err(model.route_conflict(&site, conflict));
            }
            route.project_id = project_id
                .or_else(|| index.map(|index| routes[index].project_id.clone()))
                .ok_or_else(|| invalid("A project is required to create a route"))?;
            let routes = &mut site_mut(model, &site)?.routes;
            route.id = index.map_or_else(new_id, |index| routes[index].id.clone());
            put(routes, index, route);
        }
        Edit::PutPreset {
            mut preset,
            previous,
            create_only,
        } => {
            let index = index_for_write(
                &model.presets,
                previous.as_ref(),
                &preset.name,
                create_only,
                same_preset,
            )?;
            preset.id = index.map_or_else(new_id, |index| model.presets[index].id.clone());
            put(&mut model.presets, index, preset);
        }
        Edit::PutUpstream {
            mut upstream,
            previous,
            create_only,
        } => {
            let index = index_for_write(
                &model.upstreams,
                previous.as_ref(),
                &upstream.name,
                create_only,
                same_upstream,
            )?;
            if let Some(current) = index.map(|index| &model.upstreams[index]) {
                if !current.name.eq_ignore_ascii_case(&upstream.name) {
                    ensure_upstream_unused(model, &current.name)?;
                }
            }
            upstream.id = index.map_or_else(new_id, |index| model.upstreams[index].id.clone());
            put(&mut model.upstreams, index, upstream);
        }
        Edit::Move { item, position } => match item {
            Item::Project { project } => {
                let id = model.project(&project)?.id.clone();
                move_item(&mut model.projects, |value| value.id == id, position)?;
            }
            Item::Site { site } => {
                move_item(&mut model.sites, |value| same_site(value, &site), position)?;
            }
            Item::Route {
                site,
                matcher,
                pattern,
            } => {
                let key = RouteKey { matcher, pattern };
                move_item(
                    &mut site_mut(model, &site)?.routes,
                    |value| same_route(value, &key),
                    position,
                )?;
            }
            _ => return Err(invalid("Only projects, sites and routes can be reordered")),
        },
        Edit::MoveDomain {
            project,
            site,
            position,
        } => {
            let project_id = model.project(&project)?.id.clone();
            let index = find_index(&model.projects, |project| project.id == project_id)?;
            let stored_order = &mut model.projects[index].domain_order;
            let mut domains: Vec<_> = model
                .sites
                .iter()
                .filter(|domain| {
                    domain.project_id == project_id
                        || domain
                            .routes
                            .iter()
                            .any(|route| route.project_id == project_id)
                })
                .collect();
            domains.sort_by_key(|domain| {
                stored_order
                    .iter()
                    .position(|id| id == &domain.id)
                    .unwrap_or(usize::MAX)
            });
            move_item(&mut domains, |domain| same_site(domain, &site), position)?;
            *stored_order = domains
                .into_iter()
                .map(|domain| domain.id.clone())
                .collect();
        }
        Edit::MoveProjectRoute {
            route:
                Item::Route {
                    site,
                    matcher,
                    pattern,
                },
            position,
        } => {
            let routes = &mut site_mut(model, &site)?.routes;
            let key = RouteKey { matcher, pattern };
            let index = find_index(routes, |route| same_route(route, &key))?;
            let slots: Vec<_> = routes
                .iter()
                .enumerate()
                .filter(|(_, route)| route.project_id == routes[index].project_id)
                .map(|(slot, _)| slot)
                .collect();
            let from = find_index(&slots, |slot| *slot == index)?;
            if position == 0 || position > slots.len() {
                return Err(invalid(format!(
                    "Position must be between 1 and {}",
                    slots.len()
                )));
            }
            let to = position - 1;
            for step in from..to {
                routes.swap(slots[step], slots[step + 1]);
            }
            for step in (to..from).rev() {
                routes.swap(slots[step], slots[step + 1]);
            }
        }
        Edit::MoveProjectRoute { .. } => return Err(invalid("Expected a route to reorder")),
        Edit::Delete { item } => remove(model, item)?,
        Edit::Enable { item, enabled } => match item {
            Item::Project { project } => {
                let id = model.project(&project)?.id.clone();
                let index = find_index(&model.projects, |item| item.id == id)?;
                model.projects[index].enabled = enabled;
            }
            Item::Site { site } => site_mut(model, &site)?.enabled = enabled,
            Item::Route {
                site,
                matcher,
                pattern,
            } => route_mut(model, &site, matcher, &pattern)?.enabled = enabled,
            _ => return Err(invalid("Only sites and routes have an enabled state")),
        },
        Edit::Target {
            route:
                Item::Route {
                    site,
                    matcher,
                    pattern,
                },
            target,
        } => {
            let target = match target {
                Target::Url { url } => url,
                Target::Preset { name } => model
                    .presets
                    .iter()
                    .find(|preset| preset.name == name)
                    .ok_or_else(|| invalid(format!("Preset not found: {name}")))?
                    .target
                    .clone(),
            };
            route_mut(model, &site, matcher, &pattern)?.target = target;
        }
        Edit::Target { .. } => return Err(invalid("A proxy target belongs to a route")),
    }
    Ok(())
}

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn remove(model: &mut Configuration, item: Item) -> io::Result<()> {
    match item {
        Item::Project { project } => {
            let id = model.project(&project)?.id.clone();
            let index = find_index(&model.projects, |item| item.id == id)?;
            model.projects.remove(index);
            model.sites.retain_mut(|site| {
                site.routes.retain(|route| route.project_id != id);
                if site.project_id != id {
                    return true;
                }
                let Some(route) = site.routes.first() else {
                    return false;
                };
                site.project_id = route.project_id.clone();
                true
            });
            for project in &mut model.projects {
                project
                    .domain_order
                    .retain(|id| model.sites.iter().any(|site| &site.id == id));
            }
        }
        Item::Site { site } => {
            let index = find_index(&model.sites, |value| same_site(value, &site))?;
            let site = model.sites.remove(index);
            for project in &mut model.projects {
                project.domain_order.retain(|id| id != &site.id);
            }
        }
        Item::Route {
            site,
            matcher,
            pattern,
        } => {
            let routes = &mut site_mut(model, &site)?.routes;
            let key = RouteKey { matcher, pattern };
            let index = find_index(routes, |value| same_route(value, &key))?;
            routes.remove(index);
        }
        Item::Preset { name } => {
            let index = find_index(&model.presets, |value| same_preset(value, &name))?;
            model.presets.remove(index);
        }
        Item::Upstream { name } => {
            let index = find_index(&model.upstreams, |value| same_upstream(value, &name))?;
            ensure_upstream_unused(model, &model.upstreams[index].name)?;
            model.upstreams.remove(index);
        }
    }
    Ok(())
}

fn ensure_upstream_unused(model: &Configuration, name: &str) -> io::Result<()> {
    let matches = |target: &str| {
        target
            .split_once("://")
            .and_then(|(_, rest)| rest.split(['/', '?']).next())
            .is_some_and(|authority| authority.eq_ignore_ascii_case(name))
    };
    for site in &model.sites {
        if let Some(route) = site.routes.iter().find(|route| matches(&route.target)) {
            return Err(invalid(format!(
                "Upstream {name} is used by {} · {}",
                site.name, route.pattern
            )));
        }
    }
    if let Some(preset) = model.presets.iter().find(|preset| matches(&preset.target)) {
        return Err(invalid(format!(
            "Upstream {name} is used by preset {}",
            preset.name
        )));
    }
    Ok(())
}

fn site_mut<'a>(model: &'a mut Configuration, name: &str) -> io::Result<&'a mut Site> {
    model
        .sites
        .iter_mut()
        .find(|site| site.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| invalid(format!("Site not found: {name}")))
}

fn route_mut<'a>(
    model: &'a mut Configuration,
    site: &str,
    matcher: RouteMatch,
    pattern: &str,
) -> io::Result<&'a mut Route> {
    let routes = &mut site_mut(model, site)?.routes;
    routes
        .iter_mut()
        .find(|route| route.matcher == matcher && route.pattern == pattern)
        .ok_or_else(|| invalid(format!("Route not found: {pattern}")))
}

fn same_site(site: &Site, name: &String) -> bool {
    site.name.eq_ignore_ascii_case(name)
}
fn same_route(route: &Route, key: &RouteKey) -> bool {
    route.matcher == key.matcher && route.pattern == key.pattern
}
fn move_item<T>(
    values: &mut Vec<T>,
    selected: impl Fn(&T) -> bool,
    position: usize,
) -> io::Result<()> {
    if position == 0 || position > values.len() {
        return Err(invalid(format!(
            "Position must be between 1 and {}",
            values.len()
        )));
    }
    let index = find_index(values, selected)?;
    let item = values.remove(index);
    values.insert(position - 1, item);
    Ok(())
}
fn same_upstream(upstream: &Upstream, name: &String) -> bool {
    upstream.name.eq_ignore_ascii_case(name)
}

fn same_preset(preset: &Preset, name: &String) -> bool {
    preset.name == *name
}

fn index_for_write<T, K>(
    values: &[T],
    previous: Option<&K>,
    key: &K,
    create_only: bool,
    matches: impl Fn(&T, &K) -> bool,
) -> io::Result<Option<usize>> {
    if let Some(previous) = previous {
        return find_index(values, |value| matches(value, previous)).map(Some);
    }
    let index = values.iter().position(|value| matches(value, key));
    if create_only && index.is_some() {
        return Err(invalid("An item with this name or route already exists"));
    }
    Ok(index)
}

fn find_index<T>(values: &[T], matches: impl Fn(&T) -> bool) -> io::Result<usize> {
    values
        .iter()
        .position(matches)
        .ok_or_else(|| invalid("The configuration item no longer exists"))
}

fn put<T>(values: &mut Vec<T>, index: Option<usize>, value: T) {
    if let Some(index) = index {
        values[index] = value;
    } else {
        values.push(value);
    }
}
