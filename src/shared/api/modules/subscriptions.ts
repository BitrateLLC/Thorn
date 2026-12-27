import { httpRequest } from '../../http/client'
import type {
    CouponQuoteView,
    CouponView,
    GrantSubscriptionReq,
    SaveCouponReq,
    PaymentProviderInfo,
    PortalSubscriptionView,
    PublicPlanView,
    PublicRegionView,
    SubEndpointView,
    SubOrderView,
    SubPlanView,
    SubTemplateView,
    SubscriptionPreviewResponse,
    UpdateSubscriptionReq,
    UpsertEndpointReq,
    UpsertPlanReq,
    UserLimits,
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
    /** 首页的在售套餐，不需要登录 */
    listPublicPlans: () => httpRequest<PublicPlanView[]>('/api/v1/public/plans', { skipAuth: true }),
    listPublicRegions: () => httpRequest<PublicRegionView[]>('/api/v1/public/regions', { skipAuth: true }),

    // ---- Portal ----
    getMySubscription: () => httpRequest<PortalSubscriptionView>('/api/v1/portal/subscription'),
    resetMyToken: (rotateCredentials = false) =>
        postJson<UserSubscriptionView>(
            `/api/v1/portal/subscription/reset-token?rotate_credentials=${rotateCredentials ? 'true' : 'false'}`,
        ),
    listStorePlans: () => httpRequest<SubPlanView[]>('/api/v1/portal/plans'),
    listPaymentProviders: () => httpRequest<PaymentProviderInfo[]>('/api/v1/portal/payment-providers'),
    listMyOrders: () => httpRequest<SubOrderView[]>('/api/v1/portal/orders'),
    /** months：按月付费的套餐买几个月，一次性套餐不传 */
    createMyOrder: (planId: number, paymentProvider = 'manual', couponCode?: string, months?: number) =>
        postJson<SubOrderView>('/api/v1/portal/orders', {
            plan_id: planId,
            months,
            payment_provider: paymentProvider,
            coupon_code: couponCode || undefined,
        }),
    quoteCoupon: (code: string, planId: number, months?: number) =>
        postJson<CouponQuoteView>('/api/v1/portal/coupons/quote', { code, plan_id: planId, months }),
    cancelMyOrder: (orderNo: string) =>
        postJson<SubOrderView>(`/api/v1/portal/orders/${encodeURIComponent(orderNo)}/cancel`),

    // ---- Admin: Endpoints (Direct & Relay Chain) ----
    listEndpoints: () => httpRequest<SubEndpointView[]>('/api/v1/subscriptions/endpoints'),
    createEndpoint: (payload: UpsertEndpointReq) =>
        postJson<SubEndpointView>('/api/v1/subscriptions/endpoints', payload),
    updateEndpoint: (id: number, payload: UpsertEndpointReq) =>
        putJson<SubEndpointView>(`/api/v1/subscriptions/endpoints/${id}`, payload),
    /** ids：全部线路，按新顺序排列 */
    reorderEndpoints: (ids: number[]) =>
        putJson<SubEndpointView[]>('/api/v1/subscriptions/endpoints/order', { ids }),
    deleteEndpoint: (id: number) => delJson<{ deleted: boolean }>(`/api/v1/subscriptions/endpoints/${id}`),

    // ---- Admin: Coupons ----
    listCoupons: () => httpRequest<CouponView[]>('/api/v1/subscriptions/coupons'),
    createCoupon: (payload: SaveCouponReq) => postJson<CouponView>('/api/v1/subscriptions/coupons', payload),
    updateCoupon: (id: number, payload: SaveCouponReq) =>
        putJson<CouponView>(`/api/v1/subscriptions/coupons/${id}`, payload),
    deleteCoupon: (id: number) => delJson<{ deleted: boolean }>(`/api/v1/subscriptions/coupons/${id}`),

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
    /** 永久有效和没有订阅的用户不受影响，extended 是实际延长的人数 */
    extendSubscriptions: (userIds: number[], days: number) =>
        postJson<{ extended: number }>('/api/v1/subscriptions/users/extend', { user_ids: userIds, days }),
    resetTraffic: (userIds: number[]) =>
        postJson<{ reset: number }>('/api/v1/subscriptions/users/reset-traffic', { user_ids: userIds }),
    /** 没有订阅的用户不受影响 */
    setLimits: (userIds: number[], limits: UserLimits) =>
        postJson<{ changed: number }>('/api/v1/subscriptions/users/limits', { user_ids: userIds, ...limits }),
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
