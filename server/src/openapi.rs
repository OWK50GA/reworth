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
        crate::handlers::auth::register,
        crate::handlers::auth::login,
        crate::handlers::auth::me
    ),
    components(
        schemas(crate::handlers::auth::Credentials, crate::auth::Session, crate::auth::User)
    ),
    tags(
        (name = "Accounts", description = "Account registration and authentication")
    )
)]
pub struct ApiDoc;
