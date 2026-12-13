use utoipa::{
    Modify, OpenApi,
    openapi::security::{HttpBuilder, SecurityScheme},
};

struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "bearerAuth",
                SecurityScheme::Http(
                    HttpBuilder::new()
                        .scheme(utoipa::openapi::security::HttpAuthScheme::Bearer)
                        .bearer_format("JWT")
                        .build(),
                ),
            );
        }
    }
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Reworth Backend API",
        version = env!("CARGO_PKG_VERSION")
    ),
    modifiers(&SecurityAddon),
    paths(
        crate::handlers::health::health,
        crate::handlers::health::ready,
        crate::handlers::auth::register,
        crate::handlers::auth::login,
        crate::handlers::auth::me,
        crate::handlers::marketplace::my_entitlements,
        crate::handlers::marketplace::entitlement,
        crate::handlers::marketplace::listings,
        crate::handlers::marketplace::listing,
        crate::handlers::marketplace::create_listing,
        crate::handlers::marketplace::create_trade,
        crate::handlers::marketplace::trade,
        crate::handlers::marketplace::cancel_trade,
        crate::handlers::marketplace::redeem
    ),
    components(
        schemas(crate::handlers::auth::Credentials, crate::auth::Session, crate::auth::User,
            crate::handlers::marketplace::CreateListing,
            crate::handlers::marketplace::CreateTrade,
            crate::handlers::marketplace::ListingResponse,
            crate::handlers::marketplace::EntitlementResponse,
            crate::handlers::marketplace::ListingsPage,
            crate::handlers::marketplace::EntitlementsPage,
            crate::handlers::marketplace::TradeResponse,
            crate::handlers::marketplace::ApiErrorBody)
    ),
    tags(
        (name = "Accounts", description = "Account registration and authentication"),
        (name = "Marketplace", description = "Listings, ownership-scoped entitlements and asynchronous checkout")
    )
)]
pub struct ApiDoc;
