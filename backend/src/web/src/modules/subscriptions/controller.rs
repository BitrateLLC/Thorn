use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::modules::subscriptions::contracts::{
    ConfirmOrderReq, CreateOrderReq, ExtendSubscriptionsReq, GrantSubscriptionReq, PublicPlanView,
    PublicRegionView, QuoteCouponReq, ReorderEndpointsReq, ResetTrafficReq, SaveCouponReq,
    SetLimitsReq, UpdateSubscriptionReq, UpdateTemplateReq, UpsertEndpointReq, UpsertPlanReq,
};
use crate::modules::subscriptions::features;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::response::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use serde::Deserialize;
use serde_json::{Value, json};

pub fn routes() -> Router<AppState> {
    Router::new()
        // Public subscription pull URLs (token-authenticated for proxy clients)
        .route("/sub/{token}", get(pull_subscription))
        .route("/api/v1/sub/{token}", get(pull_subscription))
        // Plans on sale and where their lines exit, for the home page (no sign-in)
        .route("/api/v1/public/plans", get(public_plans))
        .route("/api/v1/public/regions", get(public_regions))
        // Portal user subscription & store APIs
        .route("/api/v1/portal/subscription", get(portal_subscription))
        .route(
            "/api/v1/portal/subscription/reset-token",
            post(portal_reset_token),
        )
        .route("/api/v1/portal/plans", get(portal_plans))
        .route(
            "/api/v1/portal/payment-providers",
            get(portal_payment_providers),
        )
        .route(
            "/api/v1/portal/orders",
            get(portal_list_orders).post(portal_create_order),
        )
        .route(
            "/api/v1/portal/orders/{order_no}/cancel",
            post(portal_cancel_order),
        )
        // Admin subscription management APIs
        .route(
            "/api/v1/subscriptions/endpoints",
            get(admin_list_endpoints).post(admin_create_endpoint),
        )
        .route(
            "/api/v1/subscriptions/endpoints/order",
            put(admin_reorder_endpoints),
        )
        .route(
            "/api/v1/subscriptions/endpoints/{id}",
            put(admin_update_endpoint).delete(admin_delete_endpoint),
        )
        .route(
            "/api/v1/subscriptions/plans",
            get(admin_list_plans).post(admin_create_plan),
        )
        .route(
            "/api/v1/subscriptions/plans/{id}",
            put(admin_update_plan).delete(admin_delete_plan),
        )
        .route("/api/v1/subscriptions/users", get(admin_list_subscriptions))
        .route(
            "/api/v1/subscriptions/users/grant",
            post(admin_grant_subscription),
        )
        .route(
            "/api/v1/subscriptions/users/extend",
            post(admin_extend_subscriptions),
        )
        .route(
            "/api/v1/subscriptions/users/reset-traffic",
            post(admin_reset_traffic),
        )
        .route("/api/v1/subscriptions/users/limits", post(admin_set_limits))
        .route(
            "/api/v1/subscriptions/users/{user_id}",
            put(admin_update_subscription).delete(admin_delete_subscription),
        )
        .route(
            "/api/v1/subscriptions/users/{user_id}/reset-token",
            post(admin_reset_token),
        )
        .route(
            "/api/v1/subscriptions/users/{user_id}/preview",
            get(admin_preview_subscription),
        )
        .route("/api/v1/portal/coupons/quote", post(portal_quote_coupon))
        .route(
            "/api/v1/subscriptions/coupons",
            get(admin_list_coupons).post(admin_create_coupon),
        )
        .route(
            "/api/v1/subscriptions/coupons/{id}",
            put(admin_update_coupon).delete(admin_delete_coupon),
        )
        .route("/api/v1/subscriptions/orders", get(admin_list_orders))
        .route(
            "/api/v1/subscriptions/orders/{order_no}/confirm",
            post(admin_confirm_order),
        )
        .route(
            "/api/v1/subscriptions/orders/{order_no}/cancel",
            post(admin_cancel_order),
        )
        .route("/api/v1/subscriptions/templates", get(admin_list_templates))
        .route(
            "/api/v1/subscriptions/templates/{client_type}",
            put(admin_update_template),
        )
        .route(
            "/api/v1/subscriptions/templates/{client_type}/reset",
            post(admin_reset_template),
        )
}

#[derive(Debug, Deserialize)]
struct PullQuery {
    target: Option<String>,
    mode: Option<String>,
    raw: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ResetTokenQuery {
    #[serde(default)]
    rotate_credentials: bool,
}

async fn pull_subscription(
    State(state): State<AppState>,
    Path(token): Path<String>,
    Query(q): Query<PullQuery>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok());
    let raw_host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|h| {
            !h.is_empty()
                && h.len() <= 255
                && h.bytes().all(|b| {
                    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'[' | b']')
                })
        })
        .unwrap_or("localhost");
    let scheme = if state.trust_proxy {
        headers
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .filter(|s| *s == "http" || *s == "https")
            .unwrap_or("http")
    } else {
        "http"
    };
    let resolved_target =
        crate::modules::subscriptions::renderer::ClientTarget::parse(q.target.as_deref(), ua);
    let safe_token = crate::shared::security::url_encode(token.trim());
    let sub_url = format!(
        "{scheme}://{raw_host}/sub/{safe_token}?target={}",
        resolved_target.as_str()
    );
    let raw_uri = matches!(q.raw.as_deref().map(str::trim), Some("1" | "true" | "yes"));

    let output = features::render_for_token(
        &state,
        &token,
        q.target.as_deref(),
        q.mode.as_deref(),
        ua,
        &sub_url,
        raw_uri,
    )?;

    let target = output.target;
    let mut resp = Response::new(axum::body::Body::from(output.body));
    *resp.status_mut() = StatusCode::OK;
    let h = resp.headers_mut();
    if let Ok(ct) = HeaderValue::from_str(&output.content_type) {
        h.insert(header::CONTENT_TYPE, ct);
    }
    if let Ok(ui) = HeaderValue::from_str(&output.userinfo) {
        h.insert("subscription-userinfo", ui);
    }
    h.insert("profile-update-interval", HeaderValue::from_static("12"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    let is_provider = matches!(
        crate::modules::subscriptions::renderer::RenderMode::parse(q.mode.as_deref()),
        crate::modules::subscriptions::renderer::RenderMode::Provider
    ) && matches!(
        target,
        crate::modules::subscriptions::renderer::ClientTarget::Mihomo
            | crate::modules::subscriptions::renderer::ClientTarget::SingBox
            | crate::modules::subscriptions::renderer::ClientTarget::Surge
    );
    let suffix = if is_provider { "-provider" } else { "" };
    if let Ok(cd) = HeaderValue::from_str(&format!(
        "attachment; filename=\"thorn-{}{}.{}\"",
        target.as_str(),
        suffix,
        target.file_ext()
    )) {
        h.insert(header::CONTENT_DISPOSITION, cd);
    }
    Ok(resp)
}

// ---- Portal ----

async fn portal_subscription(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    principal.require_portal("portal:read", "portal")?;
    let view = features::get_portal_subscription(&state, principal.user.id).await?;
    Ok(Json(view))
}

async fn portal_reset_token(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Query(q): Query<ResetTokenQuery>,
) -> AppResult<impl IntoResponse> {
    principal.require_portal("portal:read", "portal")?;
    if q.rotate_credentials {
        // New credentials go out to every node of the plan.
        let key = format!("rotate-credentials:{}", principal.user.id);
        if !state.login_limiter.check_allowed(&key) {
            return Err(AppError::too_many_requests("重置过于频繁，请稍后再试"));
        }
        state.login_limiter.record_failure(&key);
    }
    let view =
        features::reset_subscription_token(&state, principal.user.id, q.rotate_credentials).await?;
    Ok(Json(view))
}

async fn public_plans(State(state): State<AppState>) -> AppResult<Json<Vec<PublicPlanView>>> {
    let plans = features::list_plans(&state, true)?;
    Ok(Json(plans.into_iter().map(Into::into).collect()))
}

async fn public_regions(State(state): State<AppState>) -> AppResult<Json<Vec<PublicRegionView>>> {
    Ok(Json(features::list_public_regions(&state)?))
}

async fn portal_plans(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    principal.require_portal("portal:read", "portal")?;
    let plans = features::list_plans(&state, true)?;
    Ok(Json(plans))
}

async fn portal_payment_providers(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    principal.require_portal("portal:read", "portal")?;
    Ok(Json(crate::modules::payments::features::portal_providers(
        &state,
    )?))
}

async fn portal_list_orders(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    principal.require_portal("portal:read", "portal")?;
    let orders = features::list_orders(&state, Some(principal.user.id))?;
    Ok(Json(orders))
}

async fn portal_create_order(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<CreateOrderReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_portal("portal:read", "portal")?;
    let order = features::create_order(&state, principal.user.id, req).await?;
    Ok((StatusCode::CREATED, Json(order)))
}

async fn portal_cancel_order(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(order_no): Path<String>,
) -> AppResult<impl IntoResponse> {
    principal.require_portal("portal:read", "portal")?;
    let order = features::cancel_order(&state, &order_no, Some(principal.user.id))?;
    Ok(Json(order))
}

// ---- Admin ----

async fn admin_list_endpoints(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("endpoints:read", "endpoints")?;
    Ok(Json(features::list_endpoints(&state).await?))
}

async fn admin_create_endpoint(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<UpsertEndpointReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("endpoints:create", "endpoints")?;
    if req.plan_ids.is_some() {
        principal.require_admin("plans:update", "plans")?;
    }
    let ep = features::create_endpoint(&state, req).await?;
    Ok((StatusCode::CREATED, Json(ep)))
}

async fn admin_update_endpoint(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<UpsertEndpointReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("endpoints:update", "endpoints")?;
    if req.plan_ids.is_some() {
        principal.require_admin("plans:update", "plans")?;
    }
    Ok(Json(features::update_endpoint(&state, id, req).await?))
}

async fn admin_reorder_endpoints(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<ReorderEndpointsReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("endpoints:update", "endpoints")?;
    Ok(Json(features::reorder_endpoints(&state, req).await?))
}

async fn admin_delete_endpoint(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    principal.require_admin("endpoints:delete", "endpoints")?;
    features::delete_endpoint(&state, id).await?;
    Ok(Json(json!({ "deleted": true })))
}

async fn admin_list_plans(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("plans:read", "plans")?;
    Ok(Json(features::list_plans(&state, false)?))
}

async fn admin_create_plan(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<UpsertPlanReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("plans:create", "plans")?;
    let plan = features::create_plan(&state, req).await?;
    Ok((StatusCode::CREATED, Json(plan)))
}

async fn admin_update_plan(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<UpsertPlanReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("plans:update", "plans")?;
    Ok(Json(features::update_plan(&state, id, req).await?))
}

async fn admin_delete_plan(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    principal.require_admin("plans:delete", "plans")?;
    features::delete_plan(&state, id).await?;
    Ok(Json(json!({ "deleted": true })))
}

async fn admin_list_subscriptions(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("orders:read", "orders")?;
    Ok(Json(features::list_subscriptions(&state).await?))
}

async fn admin_grant_subscription(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<GrantSubscriptionReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("orders:create", "orders")?;
    let sub = features::grant_subscription(&state, req).await?;
    Ok((StatusCode::CREATED, Json(sub)))
}

async fn admin_extend_subscriptions(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<ExtendSubscriptionsReq>,
) -> AppResult<Json<Value>> {
    principal.require_admin("orders:update", "orders")?;
    let extended = features::extend_subscriptions(&state, req)?;
    Ok(Json(json!({ "extended": extended })))
}

async fn admin_reset_traffic(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<ResetTrafficReq>,
) -> AppResult<Json<Value>> {
    principal.require_admin("orders:update", "orders")?;
    let reset = features::reset_traffic(&state, req)?;
    Ok(Json(json!({ "reset": reset })))
}

async fn admin_set_limits(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<SetLimitsReq>,
) -> AppResult<Json<Value>> {
    principal.require_admin("orders:update", "orders")?;
    let changed = features::set_limits(&state, req)?;
    Ok(Json(json!({ "changed": changed })))
}

async fn admin_update_subscription(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(user_id): Path<i64>,
    Json(req): Json<UpdateSubscriptionReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("orders:update", "orders")?;
    Ok(Json(
        features::update_subscription(&state, user_id, req).await?,
    ))
}

async fn admin_reset_token(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(user_id): Path<i64>,
    Query(q): Query<ResetTokenQuery>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("orders:update", "orders")?;
    Ok(Json(
        features::reset_subscription_token(&state, user_id, q.rotate_credentials).await?,
    ))
}

async fn admin_delete_subscription(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(user_id): Path<i64>,
) -> AppResult<Json<Value>> {
    principal.require_admin("orders:delete", "orders")?;
    features::delete_subscription(&state, user_id).await?;
    Ok(Json(json!({ "deleted": true })))
}

async fn admin_preview_subscription(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(user_id): Path<i64>,
    Query(q): Query<PullQuery>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("orders:read", "orders")?;
    let raw = matches!(q.raw.as_deref().map(str::trim), Some("1" | "true" | "yes"));
    Ok(Json(features::preview_for_user(
        &state,
        user_id,
        q.target.as_deref(),
        q.mode.as_deref(),
        raw,
    )?))
}

async fn portal_quote_coupon(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<QuoteCouponReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_portal("portal:read", "portal")?;
    Ok(Json(features::quote_coupon(
        &state,
        principal.user.id,
        req,
    )?))
}

async fn admin_list_coupons(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("coupons:read", "coupons")?;
    Ok(Json(features::list_coupons(&state)?))
}

async fn admin_create_coupon(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<SaveCouponReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("coupons:create", "coupons")?;
    Ok((
        StatusCode::CREATED,
        Json(features::create_coupon(&state, req)?),
    ))
}

async fn admin_update_coupon(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<SaveCouponReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("coupons:update", "coupons")?;
    Ok(Json(features::update_coupon(&state, id, req)?))
}

async fn admin_delete_coupon(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("coupons:delete", "coupons")?;
    features::delete_coupon(&state, id)?;
    Ok(Json(json!({ "deleted": true, "id": id })))
}

async fn admin_list_orders(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("orders:read", "orders")?;
    Ok(Json(features::list_orders(&state, None)?))
}

async fn admin_confirm_order(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(order_no): Path<String>,
    req: Option<Json<ConfirmOrderReq>>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("orders:update", "orders")?;
    let body = req.map(|Json(v)| v).unwrap_or(ConfirmOrderReq {
        provider_trade_no: None,
    });
    Ok(Json(
        features::confirm_order_paid(&state, &order_no, body).await?,
    ))
}

async fn admin_cancel_order(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(order_no): Path<String>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("orders:update", "orders")?;
    Ok(Json(features::cancel_order(&state, &order_no, None)?))
}

async fn admin_list_templates(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("system:read", "system")?;
    Ok(Json(features::list_templates(&state)?))
}

async fn admin_update_template(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(client_type): Path<String>,
    Json(req): Json<UpdateTemplateReq>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("system:update", "system")?;
    Ok(Json(features::update_template(&state, &client_type, req)?))
}

async fn admin_reset_template(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(client_type): Path<String>,
) -> AppResult<impl IntoResponse> {
    principal.require_admin("system:update", "system")?;
    Ok(Json(features::reset_template(&state, &client_type)?))
}
