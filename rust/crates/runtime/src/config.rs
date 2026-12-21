//! Listener configuration, ported from `config.py`.

/// Port of `listener_host` (`config.py:173`).
pub fn listener_host() -> &'static str {
    "127.0.0.1"
}

/// Port of `loopback_url` (`config.py:178`).
pub fn loopback_url(port: i64, path: &str) -> String {
    format!("http://{}:{port}{path}", listener_host())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_urls_use_the_listener_host() {
        assert_eq!(
            loopback_url(8792, "/responses"),
            "http://127.0.0.1:8792/responses"
        );
    }
}
