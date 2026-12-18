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
        crate::handlers::marketplace::metadata,
        crate::handlers::marketplace::create_listing,
        crate::handlers::marketplace::create_merchant_offer,
        crate::handlers::marketplace::create_trade,
        crate::handlers::marketplace::trade,
        crate::handlers::marketplace::cancel_trade,
        crate::handlers::marketplace::redeem
        ,crate::handlers::preferences::get_onboarding,
        crate::handlers::preferences::put_onboarding,
        crate::handlers::preferences::get_preferences,
        crate::handlers::preferences::put_preferences,
        crate::handlers::preferences::list_saved_searches,
        crate::handlers::preferences::create_saved_search,
        crate::handlers::preferences::update_saved_search,
        crate::handlers::preferences::delete_saved_search
        ,crate::handlers::notifications::list,
        crate::handlers::notifications::mark_read,
        crate::handlers::notifications::mark_all_read,
        crate::handlers::notifications::sync_saved,
        crate::handlers::notifications::unsave
        ,crate::handlers::guest::create,
        crate::handlers::guest::link,
        crate::handlers::guest::revoke
    ),
    components(
        schemas(crate::handlers::auth::Credentials, crate::auth::Session, crate::auth::User,
            crate::handlers::marketplace::CreateListing,
            crate::handlers::marketplace::CreateMerchantOffer,
            crate::handlers::marketplace::MerchantDisplayInput,
            crate::handlers::marketplace::CreateTrade,
            crate::handlers::marketplace::ListingResponse,
            crate::handlers::marketplace::EntitlementResponse,
            crate::handlers::marketplace::ListingsPage,
            crate::handlers::marketplace::EntitlementsPage,
            crate::handlers::marketplace::TradeResponse,
            crate::handlers::marketplace::ApiErrorBody)
            ,schemas(crate::preferences::Onboarding, crate::preferences::OnboardingStatus, crate::preferences::Preferences,
            crate::handlers::preferences::OnboardingUpdate, crate::handlers::preferences::PreferencesUpdate,
            crate::preferences::SavedSearch, crate::preferences::SavedSearchInput)
            ,schemas(crate::offer::OfferMetadata, crate::offer::OfferMerchant,
                crate::offer::OfferMedia, crate::marketplace::UnitPass)
            ,schemas(crate::notifications::Notification, crate::notifications::NotificationPage,
            crate::notifications::NotificationSync, crate::handlers::notifications::MarkAllResponse,
            crate::handlers::notifications::SavedNotificationRequest)
            ,schemas(crate::handlers::guest::GuestSessionResponse, crate::handlers::guest::GuestLinkResponse)
    ),
    tags(
        (name = "Accounts", description = "Account registration and authentication"),
        (name = "Marketplace", description = "Listings, ownership-scoped entitlements and asynchronous checkout")
        ,(name = "Preferences", description = "Onboarding and availability preferences")
        ,(name = "Notifications", description = "Authenticated in-app notification inbox")
        ,(name = "Guests", description = "Pseudonymous guest-session bootstrap")
    )
)]
pub struct ApiDoc;
