import { httpRequest } from '../../http/client'
import type {
    GrantSubscriptionReq,
    PaymentProviderInfo,
    PortalSubscriptionView,
    SubEndpointView,
    SubOrderView,
    SubPlanView,
    SubTemplateView,
    SubscriptionPreviewResponse,
    UpdateSubscriptionReq,
    UpsertEndpointReq,
    UpsertPlanReq,
    UserSubscriptionView,
} from '../models'

function postJson<T>(url: string, body?: unknown): Promise<T> {
    return httpRequest<T>(url, {
        method: 'POST',
        body: body === undefined ? undefined : JSON.stringify(body),
    })
}

function putJson<T>(url: string, body: unknown): Promise<T> {
    return httpRequest<T>(url, {
        method: 'PUT',
        body: JSON.stringify(body),
    })
}

function delJson<T>(url: string): Promise<T> {
    return httpRequest<T>(url, { method: 'DELETE' })
}

export const subscriptionApi = {
    // ---- Portal ----
    getMySubscription: () => httpRequest<PortalSubscriptionView>('/api/v1/portal/subscription'),
    resetMyToken: (rotateCredentials = false) =>
        postJson<UserSubscriptionView>(
            `/api/v1/portal/subscription/reset-token?rotate_credentials=${rotateCredentials ? 'true' : 'false'}`,
        ),
    listStorePlans: () => httpRequest<SubPlanView[]>('/api/v1/portal/plans'),
    listPaymentProviders: () => httpRequest<PaymentProviderInfo[]>('/api/v1/portal/payment-providers'),
    listMyOrders: () => httpRequest<SubOrderView[]>('/api/v1/portal/orders'),
    createMyOrder: (planId: number, paymentProvider = 'manual') =>
        postJson<SubOrderView>('/api/v1/portal/orders', {
            plan_id: planId,
            payment_provider: paymentProvider,
        }),
    cancelMyOrder: (orderNo: string) =>
        postJson<SubOrderView>(`/api/v1/portal/orders/${encodeURIComponent(orderNo)}/cancel`),

    // ---- Admin: Endpoints (Direct & Relay Chain) ----
    listEndpoints: () => httpRequest<SubEndpointView[]>('/api/v1/subscriptions/endpoints'),
    createEndpoint: (payload: UpsertEndpointReq) =>
        postJson<SubEndpointView>('/api/v1/subscriptions/endpoints', payload),
    updateEndpoint: (id: number, payload: UpsertEndpointReq) =>
        putJson<SubEndpointView>(`/api/v1/subscriptions/endpoints/${id}`, payload),
    deleteEndpoint: (id: number) => delJson<{ deleted: boolean }>(`/api/v1/subscriptions/endpoints/${id}`),

    // ---- Admin: Plans ----
    listPlans: () => httpRequest<SubPlanView[]>('/api/v1/subscriptions/plans'),
    createPlan: (payload: UpsertPlanReq) => postJson<SubPlanView>('/api/v1/subscriptions/plans', payload),
    updatePlan: (id: number, payload: UpsertPlanReq) =>
        putJson<SubPlanView>(`/api/v1/subscriptions/plans/${id}`, payload),
    deletePlan: (id: number) => delJson<{ deleted: boolean }>(`/api/v1/subscriptions/plans/${id}`),

    // ---- Admin: User Subscriptions ----
    listUserSubscriptions: () => httpRequest<UserSubscriptionView[]>('/api/v1/subscriptions/users'),
    grantSubscription: (payload: GrantSubscriptionReq) =>
        postJson<UserSubscriptionView>('/api/v1/subscriptions/users/grant', payload),
    updateSubscription: (userId: number, payload: UpdateSubscriptionReq) =>
        putJson<UserSubscriptionView>(`/api/v1/subscriptions/users/${userId}`, payload),
    resetUserToken: (userId: number, rotateCredentials = false) =>
        postJson<UserSubscriptionView>(
            `/api/v1/subscriptions/users/${userId}/reset-token?rotate_credentials=${rotateCredentials ? 'true' : 'false'}`,
        ),
    deleteSubscription: (userId: number) => delJson<{ deleted: boolean }>(`/api/v1/subscriptions/users/${userId}`),
    previewUserSubscription: (userId: number, target: string, raw = false, mode: 'full' | 'provider' = 'full') =>
        httpRequest<SubscriptionPreviewResponse>(
            `/api/v1/subscriptions/users/${userId}/preview?target=${encodeURIComponent(target)}${mode === 'provider' ? '&mode=provider' : ''}${raw ? '&raw=1' : ''}`,
        ),

    // ---- Admin: Orders ----
    listOrders: () => httpRequest<SubOrderView[]>('/api/v1/subscriptions/orders'),
    confirmOrder: (orderNo: string, providerTradeNo?: string) =>
        postJson<SubOrderView>(`/api/v1/subscriptions/orders/${encodeURIComponent(orderNo)}/confirm`, {
            provider_trade_no: providerTradeNo || undefined,
        }),
    cancelOrder: (orderNo: string) =>
        postJson<SubOrderView>(`/api/v1/subscriptions/orders/${encodeURIComponent(orderNo)}/cancel`),

    // ---- Admin: Templates ----
    listTemplates: () => httpRequest<SubTemplateView[]>('/api/v1/subscriptions/templates'),
    updateTemplate: (clientType: string, name: string, content: string) =>
        putJson<SubTemplateView>(`/api/v1/subscriptions/templates/${encodeURIComponent(clientType)}`, {
            name,
            content,
        }),
    resetTemplate: (clientType: string) =>
        postJson<SubTemplateView>(`/api/v1/subscriptions/templates/${encodeURIComponent(clientType)}/reset`),
}
