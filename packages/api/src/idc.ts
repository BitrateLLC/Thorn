import { httpRequest } from './client'
import type {
    BuyIdcReq,
    GiftChoice,
    GiftQuoteView,
    CreateIdcInstanceReq,
    IdcAction,
    IdcAddressView,
    IdcAdminInstanceView,
    IdcClusterView,
    IdcConsoleView,
    IdcFirewall,
    IdcImageView,
    IdcInstanceView,
    IdcJobView,
    IdcMetricPoint,
    IdcOptions,
    IdcOrderView,
    IdcPoolView,
    IdcProductView,
    IdcRdnsSettings,
    IdcSettings,
    IdcStoreView,
    IdcUpgradeView,
    MetricSpan,
    SaveIdcClusterReq,
    SaveIdcImageReq,
    SaveIdcPoolReq,
    SaveIdcProductReq,
    UpdateIdcInstanceReq,
} from './models'

const ADMIN = '/api/v1/idc'
const PORTAL = '/api/v1/portal/idc'

const get = <T>(url: string) => httpRequest<T>(url)
const send = <T>(method: string, url: string, body?: unknown) =>
    httpRequest<T>(url, { method, body: body === undefined ? undefined : JSON.stringify(body) })

/** 新增、修改、删除；id 为 null 时新增 */
const crud = <View, Req>(path: string) => ({
    list: () => get<View[]>(`${ADMIN}/${path}`),
    save: (id: number | null, req: Req) =>
        id === null ? send('POST', `${ADMIN}/${path}`, req) : send('PUT', `${ADMIN}/${path}/${id}`, req),
    remove: (id: number) => send('DELETE', `${ADMIN}/${path}/${id}`),
    reorder: (ids: number[]) => send('PUT', `${ADMIN}/${path}/order`, { ids }),
})

const metricsOf = (base: string) => async (id: string, span: MetricSpan) =>
    (await get<{ points: IdcMetricPoint[] }>(`${base}/instances/${id}/metrics?span=${span}`)).points
const consoleOf = (base: string) => (id: string) =>
    send<IdcConsoleView>('POST', `${base}/instances/${id}/console`)

/** 用户和管理员都能改的设置 */
const settingsOf = (base: string) => ({
    setOptions: (id: string, req: IdcOptions) => send('PUT', `${base}/instances/${id}/options`, req),
    setFirewall: (id: string, req: IdcFirewall) => send('PUT', `${base}/instances/${id}/firewall`, req),
    /** 域名留空则删除 */
    setRdns: (id: string, addressId: number, name: string) =>
        send('PUT', `${base}/instances/${id}/addresses/${addressId}/rdns`, { name }),
})

/** 管理端 */
export const idcApi = {
    settings: () => get<IdcSettings>(`${ADMIN}/settings`),
    saveSettings: (req: IdcSettings) => send<IdcSettings>('PUT', `${ADMIN}/settings`, req),
    rdns: () => get<IdcRdnsSettings>(`${ADMIN}/settings/rdns`),
    /** key 留空则不改 */
    saveRdns: (req: { url: string; key: string }) => send('PUT', `${ADMIN}/settings/rdns`, req),

    clusters: crud<IdcClusterView, SaveIdcClusterReq>('clusters'),
    rotateToken: (id: number) => send('POST', `${ADMIN}/clusters/${id}/token`),
    upgradeAgent: (id: number) => send('POST', `${ADMIN}/clusters/${id}/upgrade`),
    checkReleases: () => send('POST', `${ADMIN}/releases/check`),

    pools: crud<IdcPoolView, SaveIdcPoolReq>('pools'),
    addresses: (poolId: number) => get<IdcAddressView[]>(`${ADMIN}/pools/${poolId}/addresses`),
    natScript: async (poolId: number) =>
        (await get<{ script: string }>(`${ADMIN}/pools/${poolId}/nat`)).script,
    addAddresses: (poolId: number, addresses: string) =>
        send<{ added: number }>('POST', `${ADMIN}/pools/${poolId}/addresses`, { addresses }),
    removeAddress: (id: number) => send('DELETE', `${ADMIN}/addresses/${id}`),

    images: crud<IdcImageView, SaveIdcImageReq>('images'),
    products: crud<IdcProductView, SaveIdcProductReq>('products'),

    instances: () => get<IdcAdminInstanceView[]>(`${ADMIN}/instances`),
    createInstance: (req: CreateIdcInstanceReq) => send('POST', `${ADMIN}/instances`, req),
    updateInstance: (id: string, req: UpdateIdcInstanceReq) => send('PUT', `${ADMIN}/instances/${id}`, req),
    /** forget：只从面板移除，不动 PVE 上的机器 */
    removeInstance: (id: string, forget = false) =>
        send('DELETE', `${ADMIN}/instances/${id}${forget ? '?forget=true' : ''}`),
    jobs: (id: string) => get<IdcJobView[]>(`${ADMIN}/instances/${id}/jobs`),
    act: (id: string, action: IdcAction) => send('POST', `${ADMIN}/instances/${id}/actions`, action),
    retry: (id: string, imageId: number) => send('POST', `${ADMIN}/instances/${id}/retry`, { image_id: imageId }),

    ...settingsOf(ADMIN),
    migrate: (id: string, node: string) => send('POST', `${ADMIN}/instances/${id}/migrate`, { node }),
    /** addressId 为 null 时自动分配 */
    addAddress: (id: string, poolId: number, addressId: number | null) =>
        send('POST', `${ADMIN}/instances/${id}/addresses`, { pool_id: poolId, address_id: addressId }),
    replaceAddress: (id: string, ipId: number, addressId: number | null) =>
        send('POST', `${ADMIN}/instances/${id}/addresses/${ipId}/replace`, { address_id: addressId }),
    dropAddress: (id: string, ipId: number) => send('DELETE', `${ADMIN}/instances/${id}/addresses/${ipId}`),

    resetTraffic: (id: string) => send('POST', `${ADMIN}/instances/${id}/traffic/reset`),
    metrics: metricsOf(ADMIN),
    console: consoleOf(ADMIN),

    orders: () => get<IdcOrderView[]>(`${ADMIN}/orders`),
    confirmOrder: (no: string) => send<IdcOrderView>('POST', `${ADMIN}/orders/${no}/confirm`, {}),
    cancelOrder: (no: string) => send<IdcOrderView>('POST', `${ADMIN}/orders/${no}/cancel`),
    refundOrder: (no: string, toBalance: boolean) =>
        send<IdcOrderView>('POST', `${ADMIN}/orders/${no}/refund`, { to_balance: toBalance }),
    retryOrder: (no: string) => send<IdcOrderView>('POST', `${ADMIN}/orders/${no}/retry`),
}

/** 用户中心 */
export const myIdcApi = {
    eventsUrl: `${PORTAL}/events`,
    store: () => get<IdcStoreView>(`${PORTAL}/store`),
    instances: () => get<IdcInstanceView[]>(`${PORTAL}/instances`),
    act: (id: string, action: IdcAction) => send('POST', `${PORTAL}/instances/${id}/actions`, action),
    orders: () => get<IdcOrderView[]>(`${PORTAL}/orders`),
    buy: (req: BuyIdcReq) => send<IdcOrderView>('POST', `${PORTAL}/orders`, req),
    renew: (id: string, req: Pick<BuyIdcReq, 'months' | 'payment_provider' | 'coupon_code' | 'card_id'>) =>
        send<IdcOrderView>('POST', `${PORTAL}/instances/${id}/renew`, req),
    quoteGift: (card: GiftChoice, months: number, target: { product_id: number } | { instance_id: string }) =>
        send<GiftQuoteView>('POST', `${PORTAL}/gifts/quote`, {
            code: card.coupon_code,
            card_id: card.card_id,
            months,
            ...target,
        }),
    upgrades: (id: string) => get<IdcUpgradeView[]>(`${PORTAL}/instances/${id}/upgrades`),
    upgrade: (id: string, productId: number, provider: string) =>
        send<IdcOrderView>('POST', `${PORTAL}/instances/${id}/upgrades`, {
            product_id: productId,
            payment_provider: provider,
        }),
    ...settingsOf(PORTAL),
    buyTraffic: (id: string, gb: number, provider: string) =>
        send<IdcOrderView>('POST', `${PORTAL}/instances/${id}/traffic`, { gb, payment_provider: provider }),
    metrics: metricsOf(PORTAL),
    console: consoleOf(PORTAL),
    cancelOrder: (no: string) => send<IdcOrderView>('POST', `${PORTAL}/orders/${no}/cancel`),
}
