use super::confirm_order::confirm_order_paid;
use crate::AppState;
use crate::modules::subscriptions::contracts::{ConfirmOrderReq, SubOrderView};
use crate::shared::errors::{AppError, AppResult};
use std::collections::HashMap;

pub async fn handle_payment_webhook(
    state: &AppState,
    provider_code: &str,
    headers: &HashMap<String, String>,
    body: &[u8],
) -> AppResult<SubOrderView> {
    let normalized_provider = provider_code.trim().to_ascii_lowercase();
    let gateway = state.payments.get(&normalized_provider).ok_or_else(|| {
        AppError::not_found(format!("unknown payment provider '{normalized_provider}'"))
    })?;
    let verified = gateway.verify_webhook(headers, body)?;
    if !verified.paid {
        return Err(AppError::bad_request(
            "webhook event did not confirm payment",
        ));
    }
    let existing = state
        .subscriptions
        .require_order_by_no(&verified.order_no)?;
    if !existing
        .payment_provider
        .eq_ignore_ascii_case(&normalized_provider)
    {
        return Err(AppError::forbidden(
            "webhook provider does not match order payment_provider",
        ));
    }
    confirm_order_paid(
        state,
        &verified.order_no,
        ConfirmOrderReq {
            provider_trade_no: verified.provider_trade_no,
        },
    )
    .await
}
