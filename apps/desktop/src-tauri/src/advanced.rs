use std::{
    collections::HashSet,
    io,
    net::{IpAddr, SocketAddr},
    path::Path,
};

use crate::model::{invalid, Site, Upstream};

pub fn valid_name(value: &str) -> bool {
    value.bytes().any(|byte| byte.is_ascii_alphanumeric())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".-_".contains(&byte))
}

pub fn validate_site(site: &Site) -> io::Result<()> {
    if !valid_name(&site.name) || (site.port == 0 && site.listen.is_empty()) {
        return Err(invalid(format!(
            "Invalid site name or listener: {}",
            site.name
        )));
    }
    if !site.listen.is_empty() && site.port != 0 {
        return Err(invalid("Choose either a single port or explicit listeners"));
    }
    let mut aliases = HashSet::new();
    aliases.insert(site.name.to_ascii_lowercase());
    for alias in &site.aliases {
        let hostname = alias
            .strip_prefix("*.")
            .or_else(|| alias.strip_suffix(".*"))
            .unwrap_or(alias);
        if !valid_name(hostname) || !aliases.insert(alias.to_ascii_lowercase()) {
            return Err(invalid(format!(
                "Invalid or duplicate server name: {alias}"
            )));
        }
    }
    let mut listen = HashSet::new();
    let mut ssl = false;
    for value in &site.listen {
        let mut words = value.split_ascii_whitespace();
        let address = words.next().unwrap_or("");
        let port = address
            .parse::<u16>()
            .ok()
            .or_else(|| {
                address
                    .parse::<SocketAddr>()
                    .ok()
                    .map(|socket| socket.port())
            })
            .or_else(|| {
                address
                    .strip_prefix("*:")
                    .and_then(|port| port.parse().ok())
            });
        if !port.is_some_and(|port| port > 0) || !listen.insert(address) {
            return Err(invalid(format!(
                "Invalid or duplicate listen address: {address}"
            )));
        }
        let mut flags = HashSet::new();
        for word in words {
            if !matches!(word, "ssl" | "default_server") || !flags.insert(word) {
                return Err(invalid(format!(
                    "Unsupported or duplicate listen option: {word}"
                )));
            }
        }
        ssl |= flags.contains("ssl");
    }

    match (&site.tls, ssl) {
        (Some(tls), true) => {
            for value in [&tls.certificate, &tls.key] {
                if !Path::new(value).is_absolute()
                    || value
                        .chars()
                        .any(|value| value.is_control() || value == '$')
                {
                    return Err(invalid("TLS certificate and key must use absolute paths"));
                }
            }
        }
        (None, false) => {}
        _ => {
            return Err(invalid(
                "Supply a certificate and key together with an SSL listener",
            ))
        }
    }
    validate_fragment(
        &site.advanced,
        &[
            "listen",
            "server_name",
            "ssl_certificate",
            "ssl_certificate_key",
        ],
        &[],
    )
}

pub fn validate_upstream(upstream: &Upstream) -> io::Result<()> {
    if !valid_name(&upstream.name) || upstream.servers.is_empty() {
        return Err(invalid(
            "An upstream requires a name and at least one server",
        ));
    }
    for server in &upstream.servers {
        let address = server.split_ascii_whitespace().next().unwrap_or("");
        let valid_address = address.parse::<SocketAddr>().is_ok()
            || address.parse::<IpAddr>().is_ok()
            || address.rsplit_once(':').is_some_and(|(host, port)| {
                valid_name(host) && port.parse::<u16>().is_ok_and(|port| port > 0)
            })
            || valid_name(address);
        if !valid_address
            || server
                .chars()
                .any(|c| c.is_control() || ";{}#\\\"'".contains(c))
        {
            return Err(invalid(format!("Invalid upstream server: {server}")));
        }
    }
    validate_fragment(&upstream.advanced, &["server"], &[])
}

pub fn validate_fragment(
    fragment: &str,
    reserved: &[&str],
    reserved_at_any_depth: &[&str],
) -> io::Result<()> {
    if fragment
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err(invalid("Control character in advanced configuration"));
    }
    let mut input = fragment.chars();
    let mut depth = 0usize;
    let mut name = String::new();
    let mut word_start = true;
    let mut reading_name = true;
    let mut quote = None;
    let mut comment = false;
    let mut variable = false;
    while let Some(ch) = input.next() {
        let after_dollar = std::mem::take(&mut variable);
        if comment {
            if ch == '\n' {
                comment = false;
            }
            continue;
        }
        if let Some(delimiter) = quote {
            if ch == '\\' {
                if input.next().is_none() {
                    break;
                }
            } else if ch == delimiter {
                quote = None;
            }
            continue;
        }
        match ch {
            '#' if word_start => comment = true,
            '\'' | '"' if word_start && !reading_name => {
                quote = Some(ch);
                word_start = false;
            }
            '\\' if !reading_name => {
                if input.next().is_none() {
                    return Err(invalid("Unfinished advanced directive escape"));
                }
                word_start = false;
            }
            '\\' | '\'' | '"' => return Err(invalid("Quote the entire directive argument")),
            '$' if !reading_name => {
                variable = true;
                word_start = false;
            }
            '{' if after_dollar => variable = true,
            '{' | ';' => {
                if name.is_empty()
                    || name == "include"
                    || reserved_at_any_depth.contains(&name.as_str())
                    || (depth == 0 && reserved.contains(&name.as_str()))
                {
                    return Err(invalid(format!("Reserved or missing directive: {name}")));
                }
                if ch == '{' {
                    depth += 1;
                }
                name.clear();
                reading_name = true;
                word_start = true;
            }
            '}' if word_start => {
                if depth == 0 || !name.is_empty() {
                    return Err(invalid("Unbalanced advanced configuration block"));
                }
                depth -= 1;
                word_start = true;
            }
            ' ' | '\n' | '\r' | '\t' => {
                if !name.is_empty() {
                    reading_name = false;
                }
                word_start = true;
            }
            ch if reading_name => {
                if !ch.is_ascii_alphanumeric() && ch != '_' {
                    return Err(invalid("Invalid advanced directive name"));
                }
                name.push(ch);
                word_start = false;
            }
            _ => word_start = false,
        }
    }
    if quote.is_some() || depth != 0 || !name.is_empty() {
        return Err(invalid("Unfinished advanced configuration"));
    }
    Ok(())
}
