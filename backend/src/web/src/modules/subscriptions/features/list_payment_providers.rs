use crate::AppState;
use crate::modules::subscriptions::contracts::PaymentProviderInfo;

pub fn list_payment_providers(state: &AppState) -> Vec<PaymentProviderInfo> {
    state.payments.list()
}
