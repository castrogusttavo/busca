//! The only code that talks to the network, always on the user's request.

use std::{net::UdpSocket, process::Command};

use serde_json::Value;

fn get(url: &str, parameter: Option<&str>) -> Option<String> {
    let mut command = Command::new("curl");
    command.args(["--silent", "--fail", "--max-time", "4"]);
    if let Some(parameter) = parameter {
        command.arg("--get").arg("--data-urlencode").arg(parameter);
    }
    let output = command.arg("--").arg(url).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn public_ip() -> Option<String> {
    let text = get("https://api.ipify.org", None)?;
    let address: std::net::IpAddr = text.trim().parse().ok()?;
    Some(address.to_string())
}

/// The address used for outgoing traffic; connecting a UDP socket sends nothing.
pub fn local_ip() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("1.1.1.1:80").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}

fn parse_suggestions(body: &str) -> Vec<String> {
    let value: Value = serde_json::from_str(body).unwrap_or_default();
    let list = value.get(1).and_then(Value::as_array);
    list.into_iter()
        .flatten()
        .filter_map(|item| item.as_str().map(String::from))
        .collect()
}

pub fn suggestions(query: &str) -> Vec<String> {
    let url = "https://suggestqueries.google.com/complete/search?client=firefox&ie=utf-8&oe=utf-8";
    get(url, Some(&format!("q={query}")))
        .map(|body| parse_suggestions(&body))
        .unwrap_or_default()
}

/// The search page for a query, filling `{}` in the configured address.
pub fn search_url(template: &str, query: &str) -> String {
    let encoded = gtk4::glib::Uri::escape_string(query, None, false);
    template.replace("{}", &encoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_suggestions_and_escapes_queries() {
        assert_eq!(
            parse_suggestions(r#"["ru",["rust","ruby"]]"#),
            ["rust", "ruby"]
        );
        assert!(parse_suggestions("<html>").is_empty());
        let url = search_url("https://x/?q={}", "a b&c");
        assert_eq!(url, "https://x/?q=a%20b%26c");
    }
}
