use crate::{
    auth::AuthService,
    domain::{EntitlementId, EntitlementStatus, TradeId},
    guest::GuestActivity,
    guest::GuestSessionService,
    handlers::auth::AuthenticatedUser,
    marketplace::*,
    offer::OfferMetadata,
    ports::PortError,
    principal::BuyerPrincipal,
    trade::*,
};
use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, FromRef, Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{num::NonZeroU64, sync::Arc};
use uuid::Uuid;

#[derive(Clone)]
pub struct MarketplaceState {
    pub auth: Arc<AuthService>,
    pub service: Arc<MarketplaceService>,
    pub guests: Arc<GuestSessionService>,
}
impl FromRef<MarketplaceState> for Arc<AuthService> {
    fn from_ref(state: &MarketplaceState) -> Self {
        state.auth.clone()
    }
}
impl FromRef<MarketplaceState> for Arc<GuestSessionService> {
    fn from_ref(state: &MarketplaceState) -> Self {
        state.guests.clone()
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ApiErrorBody {
    pub message: String,
    pub status: String,
}
pub struct ApiError(StatusCode, &'static str);
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        response(
            self.0,
            ApiErrorBody {
                message: self.1.into(),
                status: self.0.as_u16().to_string(),
            },
        )
    }
}
impl From<PortError> for ApiError {
    fn from(error: PortError) -> Self {
        match error {
            PortError::NotFound => Self(StatusCode::NOT_FOUND, "resource not found"),
            PortError::Forbidden => Self(StatusCode::FORBIDDEN, "operation is not permitted"),
            PortError::Conflict => Self(
                StatusCode::CONFLICT,
                "request conflicts with current state or a previous request",
            ),
            PortError::Unavailable => Self(
                StatusCode::SERVICE_UNAVAILABLE,
                "outcome may be unknown; retry with the same idempotency key",
            ),
        }
    }
}
fn response<T: Serialize>(status: StatusCode, body: T) -> Response {
    (status, [(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}
fn bad(message: &'static str) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, message)
}
fn path(value: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, ApiError> {
    value
        .map(|Path(id)| id)
        .map_err(|_| bad("path ID must be a UUID"))
}
fn body<T>(value: Result<Json<T>, JsonRejection>) -> Result<T, ApiError> {
    value.map(|Json(value)| value).map_err(|error| {
        if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ApiError(StatusCode::PAYLOAD_TOO_LARGE, "request body exceeds 8 KiB")
        } else {
            bad("invalid JSON request or unexpected fields")
        }
    })
}
fn key(headers: &HeaderMap) -> Result<Uuid, ApiError> {
    if headers.get_all("idempotency-key").iter().count() != 1 {
        return Err(bad("one Idempotency-Key UUID header is required"));
    }
    headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| Uuid::parse_str(v).ok())
        .filter(|v| !v.is_nil())
        .ok_or_else(|| bad("Idempotency-Key must be a nonzero UUID"))
}
fn amount(value: &str) -> Result<NonZeroU64, ApiError> {
    if value.is_empty() || !value.bytes().all(|c| c.is_ascii_digit()) {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "amount must be a positive decimal integer string in shannons",
        ));
    }
    value
        .parse::<u64>()
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "amount is zero or exceeds the supported range",
        ))
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateListing {
    pub entitlement_id: Uuid,
    pub amount_shannons: String,
    #[schema(format=DateTime)]
    pub expires_at: String,
}
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateTrade {
    pub listing_id: Uuid,
    pub expected_amount_shannons: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pagination {
    #[serde(default = "default_limit")]
    pub limit: u16,
    pub after: Option<Uuid>,
}
fn default_limit() -> u16 {
    20
}
fn page(value: Result<Query<Pagination>, QueryRejection>) -> Result<PageRequest, ApiError> {
    let Query(value) = value.map_err(|_| bad("invalid pagination parameters"))?;
    PageRequest::new(value.after, value.limit).map_err(|_| bad("limit must be between 1 and 100"))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct EntitlementResponse {
    pub id: Uuid,
    pub status: &'static str,
    pub pass: UnitPass,
}
impl From<OwnedEntitlement> for EntitlementResponse {
    fn from(value: OwnedEntitlement) -> Self {
        Self {
            id: value.id.0,
            status: match value.status {
                EntitlementStatus::Draft => "draft",
                EntitlementStatus::Available => "available",
                EntitlementStatus::Reserved => "reserved",
                EntitlementStatus::Sold => "sold",
                EntitlementStatus::Redeemed => "redeemed",
                EntitlementStatus::Expired => "expired",
            },
            pass: value.pass,
        }
    }
}
#[derive(Serialize, utoipa::ToSchema)]
pub struct ListingResponse {
    pub id: Uuid,
    pub entitlement_id: Uuid,
    pub seller_id: Uuid,
    pub amount_shannons: String,
    pub asset: &'static str,
    /// Relative canonical route. The mobile/web clients prepend the configured
    /// public app origin for sharing and deep-link handling.
    pub share_url: String,
    pub metadata: Option<OfferMetadata>,
    pub pass: Option<UnitPass>,
    #[schema(format=DateTime)]
    pub expires_at: String,
}
impl From<Listing> for ListingResponse {
    fn from(value: Listing) -> Self {
        Self {
            id: value.id,
            entitlement_id: value.entitlement_id.0,
            seller_id: value.seller_id,
            amount_shannons: value.amount_shannons.to_string(),
            asset: "CKB",
            share_url: format!("/offers/{}", value.id),
            metadata: None,
            pass: None,
            expires_at: value.expires_at.to_rfc3339(),
        }
    }
}
impl ListingResponse {
    fn with_metadata_and_pass(
        value: Listing,
        metadata: Option<OfferMetadata>,
        pass: UnitPass,
    ) -> Self {
        let mut response = Self::from(value);
        response.metadata = metadata;
        response.pass = Some(pass);
        response
    }
}
#[derive(Serialize, utoipa::ToSchema)]
pub struct EntitlementsPage {
    pub items: Vec<EntitlementResponse>,
    pub next_cursor: Option<Uuid>,
}
#[derive(Serialize, utoipa::ToSchema)]
pub struct ListingsPage {
    pub items: Vec<ListingResponse>,
    pub next_cursor: Option<Uuid>,
}
#[derive(Serialize, utoipa::ToSchema)]
pub struct TradeResponse {
    pub id: Uuid,
    pub listing_id: Uuid,
    pub entitlement_id: Uuid,
    pub seller_id: Uuid,
    pub buyer_id: Uuid,
    pub amount_shannons: String,
    pub asset: &'static str,
    pub status: &'static str,
    pub unresolved: bool,
    pub cancellation_requested: bool,
    #[schema(format=DateTime)]
    pub reservation_expires_at: String,
    /// Only exposed to the buyer while awaiting payment; never a settlement secret.
    pub payment_request: Option<String>,
    /// Metadata only, not a redemption bearer code. Buyer only.
    pub credential_id: Option<Uuid>,
}
fn trade_response(value: PurchaseState, actor: Uuid) -> TradeResponse {
    let status = match value.phase {
        PurchasePhase::CreatingInvoice => "creating_invoice",
        PurchasePhase::WaitingPayment => "awaiting_payment",
        PurchasePhase::Settling => "settling",
        PurchasePhase::Completing => "completing",
        PurchasePhase::Completed => "completed",
        PurchasePhase::Cancelling => "cancelling",
        PurchasePhase::Cancelled => "cancelled",
    };
    let buyer = actor == value.reservation.buyer_id;
    let payment_request = if buyer
        && value.phase == PurchasePhase::WaitingPayment
        && !value.cancel_requested
        && !value.unresolved
    {
        value.invoice_address
    } else {
        None
    };
    TradeResponse {
        id: value.reservation.trade_id.0,
        listing_id: value.listing_id,
        entitlement_id: value.reservation.entitlement_id.0,
        seller_id: value.reservation.seller_id,
        buyer_id: value.reservation.buyer_id,
        amount_shannons: value.payment.amount_shannons.to_string(),
        asset: "CKB",
        status,
        unresolved: value.unresolved,
        cancellation_requested: value.cancel_requested,
        reservation_expires_at: value.reservation_expires_at.to_rfc3339(),
        payment_request,
        credential_id: if buyer { value.credential_id } else { None },
    }
}

pub fn router<S>(state: MarketplaceState) -> Router<S> {
    Router::new()
        .route("/v1/me/entitlements", get(my_entitlements))
        .route("/v1/entitlements/{id}", get(entitlement))
        .route("/v1/listings", get(listings).post(create_listing))
        .route("/v1/listings/{id}", get(listing))
        .route("/v1/listings/{id}/metadata", get(metadata))
        .route("/v1/trades", post(create_trade))
        .route("/v1/trades/{id}", get(trade))
        .route("/v1/trades/{id}/cancel", post(cancel_trade))
        .route("/v1/entitlements/{id}/redeem", post(redeem))
        .layer(DefaultBodyLimit::max(8192))
        .with_state(state)
}

#[utoipa::path(get,path="/v1/me/entitlements",params(("limit"=Option<u16>,Query,description="1–100, default 20"),("after"=Option<Uuid>,Query),("X-Guest-Session"=Option<String>,Header,description="Pseudonymous buyer session; mutually exclusive with Bearer")),responses((status=200,body=EntitlementsPage),(status=400,body=ApiErrorBody),(status=401,description="Account or guest session required")),security(("bearerAuth"=[])),tag="Marketplace")]
pub async fn my_entitlements(
    buyer: BuyerPrincipal,
    State(state): State<MarketplaceState>,
    query: Result<Query<Pagination>, QueryRejection>,
) -> Result<Response, ApiError> {
    let result = state.service.entitlements(buyer.id(), page(query)?).await?;
    Ok(response(
        StatusCode::OK,
        EntitlementsPage {
            items: result.items.into_iter().map(Into::into).collect(),
            next_cursor: result.next_cursor,
        },
    ))
}
#[utoipa::path(get,path="/v1/entitlements/{id}",params(("id"=Uuid,Path),("X-Guest-Session"=Option<String>,Header,description="Pseudonymous buyer session; mutually exclusive with Bearer")),responses((status=200,body=EntitlementResponse),(status=404,body=ApiErrorBody),(status=401,description="Account or guest session required")),security(("bearerAuth"=[])),tag="Marketplace")]
pub async fn entitlement(
    buyer: BuyerPrincipal,
    State(state): State<MarketplaceState>,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Response, ApiError> {
    let owner = buyer.id();
    Ok(response(
        StatusCode::OK,
        EntitlementResponse::from(
            state
                .service
                .entitlement(EntitlementId(path(id)?), owner)
                .await?,
        ),
    ))
}
#[utoipa::path(get,path="/v1/listings",params(("limit"=Option<u16>,Query,description="1–100, default 20"),("after"=Option<Uuid>,Query)),responses((status=200,body=ListingsPage),(status=400,body=ApiErrorBody)),tag="Marketplace")]
pub async fn listings(
    State(state): State<MarketplaceState>,
    query: Result<Query<Pagination>, QueryRejection>,
) -> Result<Response, ApiError> {
    let result = state.service.listings(page(query)?).await?;
    let mut items = Vec::with_capacity(result.items.len());
    for listing in result.items {
        let metadata = state.service.offer_metadata(listing.id, None).await?;
        let pass = state.service.unit_pass(listing.entitlement_id).await?;
        items.push(ListingResponse::with_metadata_and_pass(
            listing, metadata, pass,
        ));
    }
    Ok(response(
        StatusCode::OK,
        ListingsPage {
            items,
            next_cursor: result.next_cursor,
        },
    ))
}
#[utoipa::path(get,path="/v1/listings/{id}",params(("id"=Uuid,Path)),responses((status=200,body=ListingResponse),(status=404,body=ApiErrorBody)),tag="Marketplace")]
pub async fn listing(
    State(state): State<MarketplaceState>,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Response, ApiError> {
    let listing = state.service.listing(path(id)?).await?;
    let metadata = state.service.offer_metadata(listing.id, None).await?;
    let pass = state.service.unit_pass(listing.entitlement_id).await?;
    Ok(response(
        StatusCode::OK,
        ListingResponse::with_metadata_and_pass(listing, metadata, pass),
    ))
}
#[derive(Deserialize)]
pub struct MetadataQuery {
    pub version: Option<i32>,
}
#[utoipa::path(
    get,
    path="/v1/listings/{id}/metadata",
    params(("id"=Uuid,Path),("version"=Option<i32>,Query)),
    responses((status=200,body=crate::offer::OfferMetadata),(status=400,body=ApiErrorBody),(status=404,body=ApiErrorBody),(status=503,body=ApiErrorBody)),
    tag="Marketplace"
)]
pub async fn metadata(
    State(state): State<MarketplaceState>,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<MetadataQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    let id = path(id)?;
    let Query(query) = query.map_err(|_| bad("invalid metadata query"))?;
    if query.version.is_some_and(|version| version < 1) {
        return Err(bad("metadata version must be positive"));
    }
    state.service.listing(id).await?;
    let value = state
        .service
        .offer_metadata(id, query.version)
        .await?
        .ok_or(ApiError(StatusCode::NOT_FOUND, "offer metadata not found"))?;
    Ok(response(StatusCode::OK, value))
}
#[utoipa::path(post,path="/v1/listings",params(("Idempotency-Key"=Uuid,Header,description="Stable UUID reused for retries; becomes the listing ID")),request_body=CreateListing,responses((status=201,body=ListingResponse),(status=400,body=ApiErrorBody),(status=401,description="Authentication required"),(status=403,body=ApiErrorBody),(status=409,body=ApiErrorBody),(status=422,body=ApiErrorBody)),security(("bearerAuth"=[])),tag="Marketplace")]
pub async fn create_listing(
    AuthenticatedUser(user): AuthenticatedUser,
    State(state): State<MarketplaceState>,
    headers: HeaderMap,
    input: Result<Json<CreateListing>, JsonRejection>,
) -> Result<Response, ApiError> {
    let id = key(&headers)?;
    let input = body(input)?;
    let expires_at = DateTime::parse_from_rfc3339(&input.expires_at)
        .map_err(|_| {
            ApiError(
                StatusCode::UNPROCESSABLE_ENTITY,
                "expires_at must be an RFC3339 timestamp with timezone",
            )
        })?
        .with_timezone(&Utc);
    let listing = state
        .service
        .publish(Listing {
            id,
            entitlement_id: EntitlementId(input.entitlement_id),
            seller_id: user.id,
            amount_shannons: amount(&input.amount_shannons)?,
            expires_at,
        })
        .await?;
    let pass = state.service.unit_pass(listing.entitlement_id).await?;
    let mut result = response(
        StatusCode::CREATED,
        ListingResponse::with_metadata_and_pass(listing, None, pass),
    );
    result.headers_mut().insert(
        header::LOCATION,
        format!("/v1/listings/{id}").parse().unwrap(),
    );
    Ok(result)
}
#[utoipa::path(post,path="/v1/trades",params(("Idempotency-Key"=Uuid,Header,description="Stable UUID reused for retries; becomes the trade ID"),("X-Guest-Session"=Option<String>,Header,description="Pseudonymous buyer session; mutually exclusive with Bearer")),request_body=CreateTrade,responses((status=202,description="Checkout queued; poll Location",body=TradeResponse),(status=200,description="Terminal retry result",body=TradeResponse),(status=400,body=ApiErrorBody),(status=401,description="Account or guest session required"),(status=403,body=ApiErrorBody),(status=409,body=ApiErrorBody),(status=422,body=ApiErrorBody),(status=503,body=ApiErrorBody)),security(("bearerAuth"=[])),tag="Marketplace")]
pub async fn create_trade(
    buyer: BuyerPrincipal,
    State(state): State<MarketplaceState>,
    headers: HeaderMap,
    input: Result<Json<CreateTrade>, JsonRejection>,
) -> Result<Response, ApiError> {
    let id = key(&headers)?;
    let input = body(input)?;
    let result = state
        .service
        .purchase(Purchase {
            trade_id: TradeId(id),
            listing_id: input.listing_id,
            buyer_id: buyer.id(),
            expected_amount_shannons: amount(&input.expected_amount_shannons)?,
        })
        .await?;
    let status = if matches!(
        result.phase,
        PurchasePhase::Completed | PurchasePhase::Cancelled
    ) {
        StatusCode::OK
    } else {
        StatusCode::ACCEPTED
    };
    let mut result = response(status, trade_response(result, buyer.id()));
    if buyer.is_guest() {
        let _ = state
            .guests
            .record_trade_activity(buyer.id(), id, GuestActivity::CheckoutStarted)
            .await;
    }
    result.headers_mut().insert(
        header::LOCATION,
        format!("/v1/trades/{id}").parse().unwrap(),
    );
    Ok(result)
}
#[utoipa::path(get,path="/v1/trades/{id}",params(("id"=Uuid,Path),("X-Guest-Session"=Option<String>,Header,description="Pseudonymous buyer session; mutually exclusive with Bearer")),responses((status=200,body=TradeResponse),(status=401,description="Account or guest session required"),(status=403,body=ApiErrorBody),(status=404,body=ApiErrorBody)),security(("bearerAuth"=[])),tag="Marketplace")]
pub async fn trade(
    buyer: BuyerPrincipal,
    State(state): State<MarketplaceState>,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Response, ApiError> {
    let trade_id = TradeId(path(id)?);
    let result = state
        .service
        .trade_for_principal(trade_id, buyer.id(), buyer.is_guest())
        .await;
    match result {
        Ok(value) => {
            if buyer.is_guest() {
                let _ = state
                    .guests
                    .record_activity(buyer.id(), GuestActivity::TradePolled)
                    .await;
            }
            Ok(response(StatusCode::OK, trade_response(value, buyer.id())))
        }
        Err(PortError::Forbidden) if buyer.is_guest() => {
            Err(ApiError(StatusCode::NOT_FOUND, "resource not found"))
        }
        Err(error) => Err(error.into()),
    }
}
#[utoipa::path(post,path="/v1/trades/{id}/cancel",params(("id"=Uuid,Path),("X-Guest-Session"=Option<String>,Header,description="Pseudonymous buyer session; mutually exclusive with Bearer")),responses((status=202,description="Cancellation requested, not yet confirmed",body=TradeResponse),(status=200,description="Already cancelled",body=TradeResponse),(status=401,description="Account or guest session required"),(status=403,body=ApiErrorBody),(status=409,body=ApiErrorBody)),security(("bearerAuth"=[])),tag="Marketplace")]
pub async fn cancel_trade(
    buyer: BuyerPrincipal,
    State(state): State<MarketplaceState>,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Response, ApiError> {
    let trade_id = TradeId(path(id)?);
    let result = state
        .service
        .cancel_for_principal(trade_id, buyer.id(), buyer.is_guest())
        .await;
    let result = match result {
        Ok(value) => value,
        Err(PortError::Forbidden) if buyer.is_guest() => {
            return Err(ApiError(StatusCode::NOT_FOUND, "resource not found"));
        }
        Err(error) => return Err(error.into()),
    };
    let status = if result.phase == PurchasePhase::Cancelled {
        StatusCode::OK
    } else {
        StatusCode::ACCEPTED
    };
    if buyer.is_guest() {
        let _ = state
            .guests
            .record_activity(buyer.id(), GuestActivity::TradeCancelled)
            .await;
    }
    Ok(response(status, trade_response(result, buyer.id())))
}

#[utoipa::path(
    post,
    path = "/v1/entitlements/{id}/redeem",
    params(("id" = Uuid, Path)),
    params(("X-Guest-Session"=Option<String>,Header,description="Pseudonymous buyer session; mutually exclusive with Bearer")),
    responses((status = 200, description = "Entitlement redeemed", body = EntitlementResponse), (status = 401, description = "Account or guest session required"), (status = 403, body = ApiErrorBody), (status = 404, body = ApiErrorBody), (status = 409, body = ApiErrorBody)),
    security(("bearerAuth"=[])), tag = "Marketplace"
)]
pub async fn redeem(
    buyer: BuyerPrincipal,
    State(state): State<MarketplaceState>,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Response, ApiError> {
    let id = EntitlementId(path(id)?);
    let owner = buyer.id();
    state.service.redeem(id, owner).await?;
    let entitlement = state.service.entitlement(id, owner).await?;
    Ok(response(
        StatusCode::OK,
        EntitlementResponse::from(entitlement),
    ))
}
