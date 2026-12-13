use std::net::{IpAddr, SocketAddr};

use crate::{
    // auth::middleware::AuthPrincipal,
    cache,
    error::{AppError, HttpResult},
    state::AppState,
};
use axum::{
    extract::{ConnectInfo, State},
    http::Request,
    middleware::Next,
    response::Response,
};
use redis::AsyncCommands;

#[derive(Debug, Clone, Copy)]
enum RateCategory {
    Other,
    Auth,
    Ai,
    Render,
    ImageUpload,
}

impl RateCategory {
    fn limit(self) -> u64 {
        match self {
            Self::Ai => 20,
            Self::Render => 20,
            Self::ImageUpload => 10,
            Self::Other => 100,
            Self::Auth => 10,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Ai => "ai",
            Self::Render => "render",
            Self::ImageUpload => "image_upload",
            Self::Other => "other",
            Self::Auth => "auth",
        }
    }
}

pub async fn rate_limit(
    State(state): State<AppState>,
    request: Request<axum::body::Body>,
    next: Next,
) -> HttpResult<Response> {
    let path = request.uri().path();

    if matches!(path, "/health" | "/health/ready") {
        return Ok(next.run(request).await);
    }

    let category = classify(path);
    let principal = principal_key(
        &request,
        state.config.trust_proxy_headers,
        &state.config.trusted_proxy_ips,
    );

    let key = format!("seam:rate-limit:{}:{}", category.key(), principal);

    let mut redis = state.redis.clone();

    let count = cache::increment_window(&mut redis, &key, 60).await?;

    if count > category.limit() {
        let ttl: i64 = redis.ttl(&key).await?;
        let retry_after = ttl.max(1) as u64;

        return Err(AppError::RateLimitExceeded {
            retry_after_secs: retry_after,
        });
    }

    Ok(next.run(request).await)
}

fn classify(path: &str) -> RateCategory {
    if matches!(path, "/v1/auth/register" | "/v1/auth/login") {
        RateCategory::Auth
    } else if path.starts_with("/api/v1/ai/") {
        RateCategory::Ai
    } else if path.starts_with("/api/v1/render/") {
        RateCategory::Render
    } else if path.starts_with("/api/v1/uploads/") {
        RateCategory::ImageUpload
    } else {
        RateCategory::Other
    }
}

fn principal_key(
    request: &Request<axum::body::Body>,
    trust_proxy_headers: bool,
    trusted_proxy_ips: &[IpAddr],
) -> String {
    // if let Some(AuthPrincipal(user_id)) = request.extensions().get::<AuthPrincipal>() {
    //     return format!("user:{user_id}");
    // }

    let peer_ip = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(address)| address.ip());

    if trust_proxy_headers
        && peer_ip.is_some_and(|peer| trusted_proxy_ips.contains(&peer))
        && let Some(client_ip) = verified_forwarded_client(request, trusted_proxy_ips)
    {
        return format!("ip:{client_ip}");
    }

    if let Some(peer_ip) = peer_ip {
        return format!("ip:{peer_ip}");
    }

    "ip:unknown".to_string()
}

fn verified_forwarded_client(
    request: &Request<axum::body::Body>,
    trusted_proxy_ips: &[IpAddr],
) -> Option<IpAddr> {
    let addresses = request
        .headers()
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .filter_map(|value| parse_forwarded_address(value.trim()))
        .collect::<Vec<_>>();

    // X-Forwarded-For is ordered client-to-proxy. Walk from the immediate
    // proxy toward the client and stop at the first non-proxy address.
    addresses
        .into_iter()
        .rev()
        .find(|address| !trusted_proxy_ips.contains(address))
}

fn parse_forwarded_address(value: &str) -> Option<IpAddr> {
    value
        .parse::<IpAddr>()
        .ok()
        .or_else(|| value.parse::<SocketAddr>().ok().map(|address| address.ip()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;

    fn request(peer: SocketAddr, forwarded: Option<&str>) -> Request<Body> {
        let mut request = Request::new(Body::empty());
        request.extensions_mut().insert(ConnectInfo(peer));
        if let Some(forwarded) = forwarded {
            request
                .headers_mut()
                .insert("x-forwarded-for", forwarded.parse().unwrap());
        }
        request
    }

    fn request_with_forwarded_values(peer: SocketAddr, forwarded: &[&str]) -> Request<Body> {
        let mut request = Request::new(Body::empty());
        request.extensions_mut().insert(ConnectInfo(peer));
        for value in forwarded {
            request
                .headers_mut()
                .append("x-forwarded-for", (*value).parse().unwrap());
        }
        request
    }

    #[test]
    fn forwarded_header_is_ignored_without_trusted_proxy_mode() {
        let request = request("10.0.0.10:4000".parse().unwrap(), Some("203.0.113.20"));

        assert_eq!(principal_key(&request, false, &[]), "ip:10.0.0.10");
    }

    #[test]
    fn forwarded_client_with_port_is_parsed_without_trusting_left_prefixes() {
        let request = request(
            "10.0.0.10:4000".parse().unwrap(),
            Some("198.51.100.20:54321, 10.0.0.11:443"),
        );
        assert_eq!(
            principal_key(
                &request,
                true,
                &["10.0.0.10".parse().unwrap(), "10.0.0.11".parse().unwrap()]
            ),
            "ip:198.51.100.20"
        );
    }

    #[test]
    fn forwarded_client_is_used_only_when_peer_is_trusted() {
        let request = request(
            "10.0.0.10:4000".parse().unwrap(),
            Some("203.0.113.20, 10.0.0.10"),
        );

        assert_eq!(
            principal_key(&request, true, &["10.0.0.10".parse().unwrap()],),
            "ip:203.0.113.20"
        );
    }

    #[test]
    fn forwarded_client_is_ignored_when_peer_is_untrusted() {
        let request = request(
            "192.0.2.10:4000".parse().unwrap(),
            Some("203.0.113.20, 10.0.0.10"),
        );

        assert_eq!(
            principal_key(&request, true, &["10.0.0.10".parse().unwrap()],),
            "ip:192.0.2.10"
        );
    }

    #[test]
    fn forwarded_header_values_are_combined_in_order() {
        let request = request_with_forwarded_values(
            "10.0.0.10:4000".parse().unwrap(),
            &["203.0.113.20", "10.0.0.10"],
        );

        assert_eq!(
            principal_key(&request, true, &["10.0.0.10".parse().unwrap()]),
            "ip:203.0.113.20"
        );
    }

    #[test]
    fn malformed_forwarded_prefix_does_not_discard_valid_client() {
        let request = request(
            "10.0.0.10:4000".parse().unwrap(),
            Some("203.0.113.20, malformed, 10.0.0.10"),
        );

        assert_eq!(
            principal_key(&request, true, &["10.0.0.10".parse().unwrap()]),
            "ip:203.0.113.20"
        );
    }
}
