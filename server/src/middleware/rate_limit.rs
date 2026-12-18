use std::net::{IpAddr, SocketAddr};

use sha2::{Digest, Sha256};

use crate::{
    // auth::middleware::AuthPrincipal,
    cache,
    error::{AppError, HttpResult},
    state::AppState,
};
use axum::{
    extract::{ConnectInfo, State},
    http::{Method, Request},
    middleware::Next,
    response::Response,
};
use redis::AsyncCommands;

#[derive(Debug, Clone, Copy)]
enum RateCategory {
    Other,
    Auth,
    GuestSession,
    GuestTrade,
    GuestPoll,
    GuestCancel,
    Notifications,
    Ai,
    Render,
    ImageUpload,
}

impl RateCategory {
    fn key(self) -> &'static str {
        match self {
            Self::Ai => "ai",
            Self::Render => "render",
            Self::ImageUpload => "image_upload",
            Self::Other => "other",
            Self::Auth => "auth",
            Self::GuestSession => "guest_session",
            Self::GuestTrade => "guest_trade",
            Self::GuestPoll => "guest_poll",
            Self::GuestCancel => "guest_cancel",
            Self::Notifications => "notifications",
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct RateRule {
    ip_limit: u64,
    identity_limit: Option<u64>,
}

impl RateCategory {
    fn rule(self, config: &crate::config::Config) -> RateRule {
        match self {
            Self::Auth => RateRule {
                ip_limit: 10,
                identity_limit: None,
            },
            Self::GuestSession => RateRule {
                ip_limit: config.guest_session_rate_limit,
                identity_limit: None,
            },
            Self::GuestTrade => RateRule {
                ip_limit: config.guest_trade_ip_rate_limit,
                identity_limit: Some(config.guest_trade_rate_limit),
            },
            Self::GuestPoll => RateRule {
                ip_limit: config.guest_poll_ip_rate_limit,
                identity_limit: Some(config.guest_poll_rate_limit),
            },
            Self::GuestCancel => RateRule {
                ip_limit: config.guest_cancel_ip_rate_limit,
                identity_limit: Some(config.guest_cancel_rate_limit),
            },
            Self::Notifications => RateRule {
                ip_limit: config.notification_ip_rate_limit,
                identity_limit: Some(config.notification_rate_limit),
            },
            Self::Ai => RateRule {
                ip_limit: 20,
                identity_limit: None,
            },
            Self::Render => RateRule {
                ip_limit: 20,
                identity_limit: None,
            },
            Self::ImageUpload => RateRule {
                ip_limit: 10,
                identity_limit: None,
            },
            Self::Other => RateRule {
                ip_limit: 100,
                identity_limit: None,
            },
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

    let category = classify(request.method(), path);
    let ip_principal = principal_key(
        &request,
        state.config.trust_proxy_headers,
        &state.config.trusted_proxy_ips,
    );
    let mut redis = state.redis.clone();
    let rule = category.rule(&state.config);
    let window = state.config.rate_limit_window_seconds;
    let ip_key = format!("reworth:rate-limit:{}:ip:{}", category.key(), ip_principal);
    let ip_count = cache::increment_window(&mut redis, &ip_key, window).await?;
    if ip_count > rule.ip_limit {
        tracing::warn!(category = category.key(), "request rate limit exceeded");
        return Err(rate_limited(&mut redis, &ip_key).await?);
    }
    if let Some(identity_limit) = rule.identity_limit
        && let Some(identity) = request_identity(&request)
    {
        let identity_key = format!(
            "reworth:rate-limit:{}:identity:{}",
            category.key(),
            identity
        );
        let identity_count = cache::increment_window(&mut redis, &identity_key, window).await?;
        if identity_count > identity_limit {
            tracing::warn!(category = category.key(), "identity rate limit exceeded");
            return Err(rate_limited(&mut redis, &identity_key).await?);
        }
    }

    Ok(next.run(request).await)
}

async fn rate_limited(
    redis: &mut redis::aio::ConnectionManager,
    key: &str,
) -> HttpResult<AppError> {
    let ttl: i64 = redis.ttl(key).await.map_err(AppError::from)?;
    Ok(AppError::RateLimitExceeded {
        retry_after_secs: ttl.max(1) as u64,
    })
}

fn classify(method: &Method, path: &str) -> RateCategory {
    if matches!(path, "/v1/auth/register" | "/v1/auth/login") {
        RateCategory::Auth
    } else if *method == Method::POST && path == "/v1/guest/session" {
        RateCategory::GuestSession
    } else if *method == Method::POST && path == "/v1/trades" {
        RateCategory::GuestTrade
    } else if *method == Method::GET && path.starts_with("/v1/trades/") {
        RateCategory::GuestPoll
    } else if *method == Method::POST
        && path.starts_with("/v1/trades/")
        && path.ends_with("/cancel")
    {
        RateCategory::GuestCancel
    } else if path.starts_with("/v1/me/notifications") {
        RateCategory::Notifications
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

fn request_identity(request: &Request<axum::body::Body>) -> Option<String> {
    let (is_authorization, header) =
        if request.headers().get_all("x-guest-session").iter().count() == 1 {
            (false, request.headers().get("x-guest-session"))
        } else if request.headers().get_all("authorization").iter().count() == 1 {
            (true, request.headers().get("authorization"))
        } else {
            return None;
        };
    let header = header?;
    let value = header.to_str().ok()?;
    if value.is_empty() || value.len() > 4096 {
        return None;
    }
    let identity = if is_authorization {
        let mut pieces = value.split_ascii_whitespace();
        let scheme = pieces.next()?;
        let token = pieces.next()?;
        if !scheme.eq_ignore_ascii_case("bearer") || pieces.next().is_some() {
            return None;
        }
        token
    } else {
        value
    };
    Some(hex::encode(Sha256::digest(identity.as_bytes())))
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

    #[test]
    fn credential_rate_key_is_hashed_and_never_contains_the_secret() {
        let mut request = request("10.0.0.10:4000".parse().unwrap(), None);
        request
            .headers_mut()
            .insert("x-guest-session", "secret-value".parse().unwrap());
        let key = request_identity(&request).unwrap();
        assert_ne!(key, "secret-value");
        assert_eq!(key.len(), 64);
    }

    #[test]
    fn equivalent_bearer_headers_share_an_identity_key() {
        let mut first = request("10.0.0.10:4000".parse().unwrap(), None);
        first
            .headers_mut()
            .insert("authorization", "Bearer secret-value".parse().unwrap());
        let mut second = request("10.0.0.10:4000".parse().unwrap(), None);
        second
            .headers_mut()
            .insert("authorization", "  bEaReR\tsecret-value  ".parse().unwrap());

        assert_eq!(request_identity(&first), request_identity(&second));
    }

    #[test]
    fn sensitive_routes_use_separate_rate_categories() {
        assert!(matches!(
            classify(&Method::POST, "/v1/guest/session"),
            RateCategory::GuestSession
        ));
        assert!(matches!(
            classify(&Method::POST, "/v1/trades"),
            RateCategory::GuestTrade
        ));
        assert!(matches!(
            classify(&Method::GET, "/v1/trades/123"),
            RateCategory::GuestPoll
        ));
        assert!(matches!(
            classify(&Method::POST, "/v1/trades/123/cancel"),
            RateCategory::GuestCancel
        ));
        assert!(matches!(
            classify(&Method::GET, "/v1/me/notifications"),
            RateCategory::Notifications
        ));
    }
}
