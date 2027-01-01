import { httpRequest } from './client'
import type {
    AdoptIdcMachineReq,
    BuyIdcReq,
    GiftChoice,
    GiftQuoteView,
    CreateIdcInstanceReq,
    IdcAction,
    IdcAddOnQuoteView,
    IdcAddressView,
    IdcAdminInstanceView,
    IdcApiKeyView,
    IdcChoreView,
    IdcClusterView,
    IdcConsoleView,
    IdcDiskChoice,
    IdcDrift,
    IdcFirewall,
    IdcFoundView,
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
    PublicStoreView,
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
const consoleOf = (base: string) => (id: string) => send<IdcConsoleView>('POST', `${base}/instances/${id}/console`)

/** 用户和管理员都能改的设置 */
const settingsOf = (base: string) => ({
    /** 取消正在执行的操作 */
    cancel: (id: string) => send('POST', `${base}/instances/${id}/cancel`),
    setOptions: (id: string, req: IdcOptions) => send('PUT', `${base}/instances/${id}/options`, req),
    setFirewall: (id: string, req: IdcFirewall) => send('PUT', `${base}/instances/${id}/firewall`, req),
    /** 加入或退出私有网络 */
    setPrivate: (id: string, on: boolean) => send('PUT', `${base}/instances/${id}/private`, { on }),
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
    /** 节点维护；emptying 为把上面的云主机都迁走 */
    restNode: (id: number, node: string, resting: boolean, emptying = false) =>
        send('PUT', `${ADMIN}/clusters/${id}/nodes/${encodeURIComponent(node)}/rest`, { resting, emptying }),
    /** 做模板、清理残留的进度和结果，新的在前 */
    chores: (id: number) => get<IdcChoreView[]>(`${ADMIN}/clusters/${id}/chores`),
    buildTemplate: (id: number, system: string, storage: string) =>
        send('POST', `${ADMIN}/clusters/${id}/templates`, { system, storage }),
    deleteTemplate: (id: number, vmid: number) => send('DELETE', `${ADMIN}/clusters/${id}/templates/${vmid}`),
    /** PVE 里有、面板里没有的机器和备份 */
    found: (id: number) => get<IdcFoundView>(`${ADMIN}/clusters/${id}/found`),
    adopt: (id: number, req: AdoptIdcMachineReq) => send('POST', `${ADMIN}/clusters/${id}/found`, req),
    destroyLeft: (id: number, vmid: number) => send('DELETE', `${ADMIN}/clusters/${id}/found/${vmid}`),
    clearBackups: (id: number, instance: string, vmid: number) =>
        send('POST', `${ADMIN}/clusters/${id}/backups/clear`, { instance, vmid }),
    checkReleases: () => send('POST', `${ADMIN}/releases/check`),

    pools: crud<IdcPoolView, SaveIdcPoolReq>('pools'),
    addresses: (poolId: number) => get<IdcAddressView[]>(`${ADMIN}/pools/${poolId}/addresses`),
    natScript: async (poolId: number) => (await get<{ script: string }>(`${ADMIN}/pools/${poolId}/nat`)).script,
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
    /** 和 PVE 里的配置核对，返回不一样的地方 */
    check: (id: string) => send<IdcDrift[]>('POST', `${ADMIN}/instances/${id}/check`),
    /** 把 PVE 里的配置改回面板的 */
    repair: (id: string) => send('POST', `${ADMIN}/instances/${id}/repair`),
    migrate: (id: string, node: string) => send('POST', `${ADMIN}/instances/${id}/migrate`, { node }),
    /** 过户给另一个用户 */
    transfer: (id: string, username: string) => send('PUT', `${ADMIN}/instances/${id}/owner`, { username }),
    /** 手动限速，或者解除 */
    slow: (id: string, slowed: boolean) => send('PUT', `${ADMIN}/instances/${id}/slow`, { slowed }),
    /** addressId 为 null 时自动分配 */
    addAddress: (id: string, req: { pool_id: number; address_id: number | null; price_cents: number }) =>
        send('POST', `${ADMIN}/instances/${id}/addresses`, req),
    replaceAddress: (id: string, ipId: number, addressId: number | null) =>
        send('POST', `${ADMIN}/instances/${id}/addresses/${ipId}/replace`, { address_id: addressId }),
    dropAddress: (id: string, ipId: number) => send('DELETE', `${ADMIN}/instances/${id}/addresses/${ipId}`),

    /** 直接加盘、扩容或改价，不产生订单 */
    setDisk: (id: string, req: IdcDiskChoice & { price_cents: number }) =>
        send('POST', `${ADMIN}/instances/${id}/disks`, req),
    deleteDisk: (id: string, disk: string) => send('DELETE', `${ADMIN}/instances/${id}/disks/${disk}`),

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

/** 首页的在售云主机，不需要登录 */
export const listPublicServers = () => httpRequest<PublicStoreView>('/api/v1/public/servers', { skipAuth: true })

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
    quoteDisk: (id: string, choice: IdcDiskChoice) =>
        send<IdcAddOnQuoteView>('POST', `${PORTAL}/instances/${id}/disks/quote`, choice),
    buyDisk: (id: string, req: IdcDiskChoice & { payment_provider: string }) =>
        send<IdcOrderView>('POST', `${PORTAL}/instances/${id}/disks`, req),
    deleteDisk: (id: string, disk: string) => send('DELETE', `${PORTAL}/instances/${id}/disks/${disk}`),
    quoteAddress: (id: string) => send<IdcAddOnQuoteView>('POST', `${PORTAL}/instances/${id}/addresses/quote`),
    buyAddress: (id: string, provider: string) =>
        send<IdcOrderView>('POST', `${PORTAL}/instances/${id}/addresses`, { payment_provider: provider }),
    replaceAddress: (id: string, ipId: number, provider: string) =>
        send<IdcOrderView>('POST', `${PORTAL}/instances/${id}/addresses/${ipId}/replace`, {
            payment_provider: provider,
        }),
    dropAddress: (id: string, ipId: number) => send('DELETE', `${PORTAL}/instances/${id}/addresses/${ipId}`),
    /** 只有按小时计费的能自己删除 */
    removeInstance: (id: string) => send('DELETE', `${PORTAL}/instances/${id}`),

    keys: () => get<IdcApiKeyView[]>(`${PORTAL}/keys`),
    createKey: async (name: string, readOnly: boolean, proof: string) =>
        (await send<{ key: string }>('POST', `${PORTAL}/keys`, { name, read_only: readOnly, proof })).key,
    removeKey: (id: number) => send('DELETE', `${PORTAL}/keys/${id}`),
    metrics: metricsOf(PORTAL),
    console: consoleOf(PORTAL),
    cancelOrder: (no: string) => send<IdcOrderView>('POST', `${PORTAL}/orders/${no}/cancel`),
}
