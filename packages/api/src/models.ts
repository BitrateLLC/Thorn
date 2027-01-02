export interface UserMetricsDelta {
    user: string
    up: number
    down: number
    active_conns: number
    online_ips: string[]
}

/** Rose Agent 上报的、未能应用的面板指令（report_metrics.sync_errors） */
export interface SyncErrorReport {
    kind: 'sync_nodes' | 'update_users' | 'update_routing' | string
    /** 被拒绝的 sync_nodes revision */
    revision?: number
    /** update_users 失败的节点 */
    node_id?: number
    error: string
    /** Agent 端失败时间（unix 秒） */
    at: number
}

export interface MachineView {
    id: number
    machine_id: string
    name: string
    /** 只发给能编辑这台机器的管理员 */
    token?: string
    remark: string
    /** 地区码（HK / JP / SG ...），用于卡片右上角旗帜 */
    region: string | null
    /** 客户端订阅默认连接域名或公网 IP（留空时自动回退到探针上报的 ipv4 / ipv6） */
    public_host: string | null
    /** 流量上限（字节），用于算使用百分比；null 表示不限 */
    traffic_limit_bytes: number | null
    /** 到期时间（unix 秒），用于算剩余天数 */
    expires_at: number | null
    online: boolean
    sync_status: 'synced' | 'pending' | 'failed' | 'offline' | string
    desired_revision: number
    applied_revision: number
    /** 为空表示 Agent 没有未能应用的指令 */
    sync_errors: SyncErrorReport[]
    routing: Record<string, unknown> | null
    agent_version: string | null
    os: string | null
    arch: string | null
    os_name: string | null
    kernel_version: string | null
    cpu_model: string | null
    cpu_cores: number | null
    virtualization: string | null
    tcp_cc: string | null
    ipv4: string | null
    ipv6: string | null
    supported_protocols: string[]
    supported_transports: string[]
    uptime_secs: number | null
    host_uptime_secs: number | null
    cpu_percent: number | null
    /** `cpu_percent` 兼容别名 */
    cpu_pct?: number | null
    load_1m: number | null
    load_5m: number | null
    load_15m: number | null
    processes: number | null
    mem_total_kb: number | null
    mem_avail_kb: number | null
    mem_total_bytes: number | null
    mem_used_bytes: number | null
    swap_total_bytes: number | null
    swap_used_bytes: number | null
    disk_total_bytes: number | null
    disk_used_bytes: number | null
    disk_total_kb?: number | null
    disk_used_kb?: number | null
    net_rx_bps: number | null
    net_tx_bps: number | null
    net_total_rx_bytes: number | null
    net_total_tx_bytes: number | null
    tcp_conns: number | null
    udp_conns: number | null
    remote_addr: string | null
    last_seen_at: number | null
    node_count: number
    enabled_node_count: number
    running_node_count: number
    active_conns: number
    total_up: number
    total_down: number
    created_at: number
    updated_at: number
}

/** 升级失败或未执行的原因；host 表示由机器返回，原文在 error 里 */
export type UpgradeReason = 'offline' | 'unsupported' | 'current' | 'stopped' | 'no_answer' | 'timeout' | 'host'

export interface MachineUpgrade {
    machine_id: string
    /** Agent 是否支持从面板升级 */
    supported: boolean
    outdated: boolean
    /** 面板启动以来的最近一次升级 */
    job: {
        state: 'queued' | 'running' | 'done' | 'failed' | 'skipped'
        version: string
        reason: UpgradeReason | null
        error: string | null
        at: number
    } | null
}

export interface UpgradeOverview {
    /** Rose 最新版本的标签；还没查到时为 null */
    latest: string | null
    checked_at: number | null
    check_error: string | null
    machines: MachineUpgrade[]
}

export interface NodeView {
    id: number
    /** Set on a forward route's entry listener, which only the route may change. */
    managed_by?: { endpoint_id: number; endpoint_name: string }
    machine_id: string
    name: string
    tag: string
    protocol: string
    listen: string
    port: number
    enabled: boolean
    config: Record<string, unknown>
    users: Record<string, unknown>[]
    runtime_status: 'running' | 'error' | 'pending' | 'stopped' | 'disabled' | 'offline' | string
    runtime_error: string | null
    active_conns: number
    total_conns: number
    total_up: number
    total_down: number
    online_users: UserMetricsDelta[]
    last_report_at: number | null
    created_at: number
    updated_at: number
}

export interface SyncLogView {
    id: number
    machine_id: string
    event_type: string
    revision: number | null
    detail: string
    created_at: number
}

export interface OverviewResponse {
    machines_total: number
    machines_online: number
    nodes_total: number
    nodes_enabled: number
    nodes_running: number
    nodes_error: number
    active_conns: number
    total_up: number
    total_down: number
    database: string
    migrations_applied: number
}

export interface DashboardView {
    today_revenue_cents: number
    today_revenue_delta_pct: number
    month_revenue_cents: number
    month_revenue_delta_pct: number
    pending_tickets: number
    pending_commission_cents: number
    month_new_users: number
    month_new_users_delta_pct: number
    total_users: number
    active_users: number
    month_upload_bytes: number
    month_download_bytes: number
    today_upload_bytes: number
    today_download_bytes: number
    total_revenue_cents: number
    revenue_orders: number
    avg_order_cents: number
    total_commission_cents: number
    commission_orders: number
    commission_ratio: number
    /** 所选区间内每天一项（含无收入的日子）；total_revenue_cents 等区间合计与之对应。 */
    daily_revenue: { date: string; cents: number; orders: number }[]
}

export interface DispatchResult {
    machine_id: string
    revision: number
    pushed: boolean
    node_count: number
    /** Agent 版本太旧，有一部分要等它升级后才下发 */
    needs_upgrade: boolean
}

export interface NodeMutationResponse {
    node: NodeView
    dispatch: DispatchResult
}

export interface CreateMachineReq {
    /** 留空时后端按显示名称生成 */
    machine_id?: string
    name: string
    token?: string
    remark: string
    region?: string | null
    public_host?: string | null
    traffic_limit_bytes?: number | null
    expires_at?: number | null
}

export interface UpdateMachineReq {
    name: string
    remark: string
    token?: string
    region?: string | null
    public_host?: string | null
    traffic_limit_bytes?: number | null
    expires_at?: number | null
}

export interface CreateNodeReq {
    machine_id: string
    name: string
    protocol: string
    listen: string
    port: number
    enabled: boolean
    config: Record<string, unknown>
    users: Record<string, unknown>[]
}

export interface UpdateNodeReq {
    name: string
    protocol: string
    listen: string
    port: number
    enabled: boolean
    config: Record<string, unknown>
    users: Record<string, unknown>[]
}

// ---- PBAC / IAM / Auth ----

export type PolicyEffect = 'allow' | 'deny'

export interface PolicyCondition {
    scopes?: string[]
    regions?: string[]
    resource_ids?: string[]
    ip_prefixes?: string[]
}

export interface PolicyStatement {
    effect: PolicyEffect
    actions: string[]
    resources: string[]
    conditions?: PolicyCondition
    description?: string
}

export interface PermissionGrant {
    code: string
    effect: PolicyEffect
}

export interface PermissionView {
    id: number
    code: string
    name: string
    resource: string
    action: string
    category: string
    description: string
    is_system: boolean
    created_at: number
}

export interface CreatePermissionReq {
    code: string
    name: string
    resource: string
    action: string
    category: string
    description: string
}

export interface PermissionGroupView {
    id: number
    slug: string
    name: string
    description: string
    /** 由「进入管理后台」权限决定，不能单独设置 */
    is_admin: boolean
    is_system: boolean
    enabled: boolean
    /** 新注册的用户加入这个组 */
    register_default: boolean
    grants: PermissionGrant[]
    policies: PolicyStatement[]
    user_count: number
    created_at: number
    updated_at: number
}

export interface MoveUsersReq {
    user_ids: number[]
    group_id: number
}

export interface SetUsersEnabledReq {
    user_ids: number[]
    enabled: boolean
}

export interface CreateGroupReq {
    slug: string
    name: string
    description: string
    enabled: boolean
    grants: PermissionGrant[]
    policies: PolicyStatement[]
}

export interface UpdateGroupReq {
    name: string
    description: string
    enabled: boolean
    grants: PermissionGrant[]
    policies: PolicyStatement[]
}

export interface UserView {
    id: number
    username: string
    display_name: string
    email: string
    /** 用户用验证码或第三方登录证明过这个邮箱是自己的 */
    email_verified: boolean
    group_id: number
    group_slug: string
    group_name: string
    group_is_admin: boolean
    enabled: boolean
    remark: string
    last_login_at: number | null
    last_login_ip: string | null
    created_at: number
    updated_at: number
}

export interface CreateUserReq {
    username: string
    display_name: string
    email: string
    password: string
    group_id: number
    enabled: boolean
    remark: string
}

export interface UpdateUserReq {
    display_name: string
    email: string
    group_id: number
    enabled: boolean
    remark: string
    password?: string
}

export interface AuthConfigView {
    site_name: string
    allow_register: boolean
    /** 还没有任何账户，必须先完成首次初始化。 */
    needs_setup: boolean
    /** 初始化时要提供令牌：THORN_SETUP_TOKEN，没设置时在服务端启动日志里。 */
    setup_token_required: boolean
    setup_min_password_len: number
    /** 站点已开启邮件：可以用邮箱找回密码，修改邮箱需验证 */
    email_enabled: boolean
    /** 注册需用验证码确认邮箱 */
    register_email_required: boolean
    /** 只允许这些域名的邮箱注册；为空时不限制 */
    register_email_domains: string[]
    /** Cloudflare 人机验证的 Site Key；没开启时为空 */
    turnstile_site_key: string
}

export interface TurnstileSettingsView {
    enabled: boolean
    site_key: string
    secret_set: boolean
}

export interface TurnstileSettingsReq {
    enabled: boolean
    site_key: string
    /** 留空表示不修改 */
    secret_key: string
    /** 用这组 Key 通过的一次验证；开启或换 Key 时必须有 */
    token: string
}

export interface EmailCodeSentView {
    message: string
    /** 多少秒后才能再次获取 */
    cooldown: number
}

export interface SetupReq {
    username: string
    display_name: string
    email: string
    password: string
    setup_token: string
}

export interface AuthUserView {
    id: number
    username: string
    display_name: string
    email: string
    group_id: number
    group_slug: string
    group_name: string
    group_is_admin: boolean
    session_scope: 'portal' | 'admin' | string
    can_access_admin: boolean
    can_access_portal: boolean
    effective_permissions: string[]
    policies: PolicyStatement[]
    last_login_at: number | null
    /** 订阅链接使用的地址；空表示用当前访问的地址 */
    sub_base: string
}

export interface AuthSessionView {
    /** 访问令牌；刷新令牌在 Cookie 里 */
    token: string
    /** 访问令牌还有多少秒过期 */
    expires_in: number
    scope: 'portal' | 'admin' | string
    user: AuthUserView
}

export interface EvaluatePbacReq {
    user_id?: number
    group_id?: number
    action: string
    resource?: string
    scope?: string
    region?: string
    resource_id?: string
    client_ip?: string
}

export interface EvalDecisionView {
    allowed: boolean
    matched_effect: PolicyEffect | null
    reason: string
}

// ---- Subscriptions, Relay Endpoints, Plans, Orders & Templates ----

export interface EndpointHopView {
    node_id: number
    machine_id: string
    machine_name: string
    machine_region: string | null
    node_name: string
    protocol: string
    port: number
    enabled: boolean
    online: boolean
}

/** The panel-managed Dokodemo-door listener on the entry machine of a forward route. */
export interface EndpointRelayView {
    node_id: number
    machine_id: string
    machine_name: string
    machine_region: string | null
    port: number
    target: string
    udp: boolean
    proxy_protocol: boolean
    enabled: boolean
    online: boolean
    runtime_status: string
    runtime_error: string | null
}

export type EndpointMode = 'direct' | 'chain' | 'forward'

export interface SubEndpointView {
    id: number
    name: string
    mode: EndpointMode | string
    node_id: number | null
    chain_node_ids: number[]
    hops: EndpointHopView[]
    relay: EndpointRelayView | null
    relay_proxy_protocol: boolean
    /** 中转线路经由面板不管理的外部转发进入，入口就是 host_override:port_override */
    relay_external: boolean
    relay_trusted_ips: string[]
    host_override: string | null
    port_override: number | null
    sni_override: string | null
    fingerprint: string | null
    skip_cert_verify: boolean
    rate_multiplier: number
    sort_order: number
    enabled: boolean
    client_overrides: Record<string, unknown>
    remark: string
    created_at: number
    updated_at: number
}

export interface UpsertEndpointReq {
    name: string
    mode: EndpointMode
    node_id?: number | null
    chain_node_ids: number[]
    relay_machine_id?: string | null
    relay_port?: number | null
    relay_proxy_protocol?: boolean
    relay_external?: boolean
    relay_trusted_ips?: string[]
    /** 线路所属的套餐；不传则不改动套餐，传了就以此为准（需要 plans:update） */
    plan_ids?: number[]
    host_override?: string | null
    port_override?: number | null
    sni_override?: string | null
    fingerprint?: string | null
    skip_cert_verify: boolean
    rate_multiplier: number
    enabled: boolean
    client_overrides: Record<string, unknown>
    remark: string
}

/** 流量什么时候重置：每月 value 号，或从购买起每 value 天 */
export type TrafficReset = { kind: 'none' } | { kind: 'month_day' | 'days'; value: number }

/** 套餐怎么卖、流量怎么重置 */
export interface PlanBilling {
    /** monthly：price_cents 是一个月的价格，用户选买几个月；fixed：付一次用 duration_days 天 */
    mode: 'fixed' | 'monthly'
    month_options: number[]
    /** 用户可以自己填月数 */
    custom_months: boolean
    /** 满 months 个月减 percent_off% */
    discounts: { months: number; percent_off: number }[]
    reset: TrafficReset
    /** 续费时也把已用流量清零 */
    reset_on_renew: boolean
}

export interface SubPlanView {
    id: number
    slug: string
    name: string
    description: string
    price_cents: number
    currency: string
    duration_days: number
    traffic_limit_bytes: number | null
    speed_limit_bps: number | null
    device_limit: number | null
    endpoint_ids: number[]
    endpoint_count: number
    visible: boolean
    enabled: boolean
    sort_order: number
    billing: PlanBilling
    created_at: number
    updated_at: number
}

/** 首页展示的在售套餐（不需要登录） */
export type PublicPlanView = Pick<
    SubPlanView,
    | 'id'
    | 'name'
    | 'description'
    | 'price_cents'
    | 'currency'
    | 'duration_days'
    | 'traffic_limit_bytes'
    | 'speed_limit_bps'
    | 'device_limit'
    | 'endpoint_count'
    | 'billing'
>

/** 在售套餐里线路的出口地区 */
export interface PublicRegionView {
    code: string
    line_count: number
}

export interface UpsertPlanReq {
    slug: string
    name: string
    description: string
    price_cents: number
    currency: string
    duration_days: number
    traffic_limit_bytes?: number | null
    speed_limit_bps?: number | null
    device_limit?: number | null
    endpoint_ids: number[]
    visible: boolean
    enabled: boolean
    sort_order: number
    billing: PlanBilling
}

export interface UserSubscriptionView {
    id: number
    user_id: number
    username: string
    display_name: string
    plan_id: number | null
    plan_name: string | null
    status: 'active' | 'expired' | 'quota_exceeded' | 'suspended' | string
    effective_active: boolean
    sub_token: string
    proxy_uuid: string
    traffic_limit_bytes: number | null
    used_up: number
    used_down: number
    /** 实际生效的限制；null 为不限 */
    speed_limit_bps: number | null
    device_limit: number | null
    /** 单独给这个用户设置的；null 为跟随套餐，0 为不限 */
    own_speed_limit_bps: number | null
    own_device_limit: number | null
    started_at: number
    expires_at: number | null
    reset: TrafficReset
    next_reset_at: number | null
    endpoint_count: number
    created_at: number
    updated_at: number
}

export interface GrantSubscriptionReq {
    user_id: number
    plan_id: number
    duration_days?: number | null
    /** 按月付费的套餐开通几个月 */
    months?: number | null
    traffic_limit_bytes?: number | null
    reset_usage: boolean
}

/** 没写的不改；null 为跟随套餐，0 为不限 */
export interface UserLimits {
    speed_limit_bps?: number | null
    device_limit?: number | null
}

export interface UpdateSubscriptionReq {
    plan_id?: number | null
    status: string
    traffic_limit_bytes?: number | null
    expires_at?: number | null
    reset_usage: boolean
}

export interface SubOrderView {
    id: number
    order_no: string
    /** 买家账户已删除时为 null，username 仍是当时的用户名 */
    user_id: number | null
    username: string
    plan_id: number
    plan_name: string
    amount_cents: number
    currency: string
    payment_provider: string
    provider_trade_no: string | null
    status: 'pending' | 'paid' | 'cancelled' | 'refunded' | string
    paid_at: number | null
    payment_instructions: string | null
    checkout_url: string | null
    created_at: number
    updated_at: number
    /** 用了打折卡时的卡与减免金额；amount_cents 已是减免后的实付金额 */
    coupon_code: string | null
    discount_cents: number
    /** 买了几个月；一次性套餐为 0 */
    months: number
}

export type GiftShop = 'plans' | 'servers'

export interface GiftDiscount {
    /** percent：value 为折扣百分比；amount：value 为减免的分 */
    unit: 'percent' | 'amount'
    value: number
    /** amount 时：每个月都减，而不是整单减一次 */
    per_month: boolean
    /** 只优惠前几个月；为空表示买多久优惠多久 */
    max_months: number | null
    /** 用在哪：订阅套餐还是云主机 */
    scope: GiftShop
    /** 为空表示所有套餐 */
    plan_ids: number[]
    /** 云主机产品，为空表示所有产品 */
    product_ids: number[]
    /** 可以和套餐的长期折扣同时使用 */
    stackable: boolean
}

/** 礼品卡能做什么 */
export type GiftEffect =
    | ({ kind: 'discount' } & GiftDiscount)
    | { kind: 'balance'; cents: number; currency: string }
    | { kind: 'traffic_reset'; scope: GiftShop }

/** 一批礼品卡 */
export interface GiftView {
    id: number
    name: string
    effect: GiftEffect
    /** 通用码；一人一码的为空 */
    code: string | null
    max_uses: number | null
    per_user_limit: number | null
    starts_at: number | null
    expires_at: number | null
    enabled: boolean
    /** 一人一码的张数，不含作废的 */
    issued: number
    /** 已兑换，或者用在待支付、已支付的订单上 */
    used: number
    created_at: number
    updated_at: number
}

export type SaveGiftReq = Omit<GiftView, 'id' | 'issued' | 'used' | 'created_at' | 'updated_at'> & {
    /** 一人一码时生成几张，只在新建时用 */
    count?: number
}

/** 新生成的卡，卡密只在这里出现一次 */
export interface IssuedGiftsView {
    gift: GiftView
    codes: string[]
}

export type GiftCardState = 'unused' | 'held' | 'used' | 'void'

export interface GiftCardView {
    id: number
    /** 卡密的最后几位 */
    tail: string
    /** held：存在某个用户的账户里 */
    state: GiftCardState
    username: string | null
    used_at: number | null
    created_at: number
}

export interface GiftUseView {
    username: string
    used_at: number
    /** 打折卡用在哪笔订单 */
    order_no: string | null
    discount_cents: number
    currency: string
    target: string
}

export interface GiftPage<T> {
    items: T[]
    total: number
    page_size: number
}

/** 兑换前看到的内容 */
export interface GiftPreviewView {
    effect: GiftEffect
    expires_at: number | null
    /** 重置流量时可以选的对象；套餐只有一个，id 为空 */
    targets: { id: string; name: string; used_bytes: number }[]
    /** 现在用不上的原因 */
    problem: string | null
}

/** 存在账户里的打折卡 */
export interface HeldGiftView {
    id: number
    label: string
    effect: GiftDiscount
    expires_at: number | null
}

export interface MyGiftsView {
    held: HeldGiftView[]
    redemptions: { id: number; effect: GiftEffect; target: string; created_at: number }[]
}

/** 结账时用哪张打折卡：输入的卡密，或者账户里的 */
export type GiftChoice = { coupon_code?: string; card_id?: number }

export interface GiftQuoteView {
    /** 订单上怎么称呼这张卡 */
    code: string
    original_cents: number
    discount_cents: number
    amount_cents: number
    /** 只优惠了前几个月时，是几个月 */
    only_months: number | null
    /** 所选时长已有长期折扣，而这张卡不能叠加：不减钱，下单也不能带上 */
    blocked_by_term: boolean
}

export type TicketStatus = 'open' | 'answered' | 'closed'

export interface TicketView {
    id: number
    user_id: number
    username: string
    display_name: string
    subject: string
    /** open：等待客服；answered：客服已回复；closed：已关闭 */
    status: TicketStatus
    message_count: number
    created_at: number
    updated_at: number
}

export interface TicketMessageView {
    id: number
    is_staff: boolean
    author: string
    body: string
    created_at: number
}

export interface TicketDetailView {
    ticket: TicketView
    messages: TicketMessageView[]
}

export interface PaymentProviderInfo {
    code: string
    /** 支付网关类型（stripe、epay……），用来选图标 */
    kind: string
    name: string
    description: string
    enabled: boolean
    requires_redirect: boolean
}

export interface SubTemplateView {
    client_type: 'mihomo' | 'singbox' | 'surge' | string
    name: string
    content: string
    is_custom: boolean
    updated_at: number | null
}

export interface PortalEndpointSummary {
    id: number
    name: string
    mode: 'direct' | 'chain' | string
    hop_count: number
    exit_protocol: string | null
    exit_region: string | null
    rate_multiplier: number
    online: boolean
}

export interface ClientTargetInfo {
    target: string
    label: string
    supports_chain: boolean
    path: string
    provider_path: string | null
}

export interface PortalSubscriptionView {
    subscription: UserSubscriptionView | null
    endpoints: PortalEndpointSummary[]
    sub_path: string | null
    clients: ClientTargetInfo[]
}

export interface SubscriptionPreviewResponse {
    target: string
    content_type: string
    userinfo_header: string
    body: string
    /** 实际写入配置的线路数 */
    node_count: number
    /** 线路缺失或不可达的原因 */
    issues: string[]
}

// ---- 邮件与 Telegram 通知 ----

export type MailSecurity = 'tls' | 'starttls' | 'none'

export interface MailSettings {
    enabled: boolean
    host: string
    port: number
    security: MailSecurity
    username: string
    /** 留空表示保留已保存的密码 */
    password: string
    from_address: string
    from_name: string
    /** 注册时必须用验证码确认邮箱 */
    verify_register: boolean
}

export interface TelegramSettings {
    enabled: boolean
    /** 留空表示保留已保存的 Token */
    bot_token: string
    chat_id: string
    /** 为空时使用 https://api.telegram.org */
    api_base: string
}

export type PaymentFieldKind = 'text' | 'secret' | 'url' | 'textarea' | 'select'

/** 支付网关声明的配置字段，设置页据此生成表单 */
export interface PaymentFieldSpec {
    key: string
    label: string
    kind: PaymentFieldKind
    required: boolean
    placeholder: string
    help: string
    default: string
    options: { value: string; label: string }[]
}

/** 一种支付网关（人工确认、Stripe、易支付……） */
export interface PaymentGatewayMeta {
    kind: string
    label: string
    description: string
    docs_url: string
    /** 需要支付平台回调本面板，因此必须填写站点地址 */
    uses_webhook: boolean
    webhook_help: string
    /** 只支持这些货币；为空表示不限 */
    currencies: string[]
    fields: PaymentFieldSpec[]
}

export interface PaymentChannelView {
    code: string
    kind: string
    name: string
    description: string
    enabled: boolean
    /** 非密钥字段 */
    config: Record<string, string>
    /** 已保存了值的密钥字段（密钥本身不会返回） */
    secrets_set: string[]
    webhook_url: string | null
}

export interface PaymentSettingsView {
    public_url: string
    channels: PaymentChannelView[]
    gateways: PaymentGatewayMeta[]
}

/** 保存时提交的渠道；密钥留空表示沿用已保存的值 */
export interface PaymentChannelReq {
    code: string
    kind: string
    name: string
    description: string
    enabled: boolean
    config: Record<string, string>
}

export interface UpdatePaymentSettingsReq {
    public_url: string
    channels: PaymentChannelReq[]
}

export interface NotifyEvents {
    machine_offline: boolean
    sync_failed: boolean
    idc_problem: boolean
    order_paid: boolean
    ticket_new: boolean
    ticket_reply: boolean
    expiry_reminder: boolean
    expiry_reminder_days: number
}

/** 站点与安全设置 */
export interface SiteSettings {
    site_name: string
    /** 订阅链接使用的地址；空表示用当前访问的地址 */
    sub_base: string
    session_days: number
    login_lock: boolean
    register_open: boolean
    /** 只允许这些域名的邮箱注册；为空时不限制 */
    register_email_domains: string[]
}

export interface NotificationSettingsView {
    mail: Omit<MailSettings, 'password'> & { password_set: boolean }
    telegram: Omit<TelegramSettings, 'bot_token'> & { bot_token_set: boolean }
    events: NotifyEvents
}

export interface NotificationSettingsReq {
    mail: MailSettings
    telegram: TelegramSettings
    events: NotifyEvents
}

// ---- 常见问题与公告 ----

/** *_en 是英文界面用的文字，留空时显示中文 */
export interface PublicFaqView {
    id: number
    question: string
    answer: string
    question_en: string
    answer_en: string
}

export interface FaqView extends PublicFaqView {
    enabled: boolean
    updated_at: number
}

export type SaveFaqReq = Omit<FaqView, 'id' | 'updated_at'>

/** all：所有人，包括首页访客；users：登录后的用户 */
export type AnnouncementAudience = 'all' | 'users'
/** 没读过的人怎么看到它；三种都会出现在公告列表里 */
export type AnnouncementDisplay = 'popup' | 'banner' | 'list'

export interface PublishedAnnouncementView {
    id: number
    title: string
    body: string
    title_en: string
    body_en: string
    display: AnnouncementDisplay
    /** 重新发布后会变，读过的人也会重新看到 */
    published_at: number
}

export interface AnnouncementView extends Omit<PublishedAnnouncementView, 'published_at'> {
    audience: AnnouncementAudience
    enabled: boolean
    /** 从未发布过时为 null */
    published_at: number | null
    updated_at: number
}

export type SaveAnnouncementReq = Omit<AnnouncementView, 'id' | 'published_at' | 'updated_at'> & {
    /** 修改时让读过的人重新看到 */
    republish?: boolean
}

// ---- 邮件管理 ----

export type MailFormat = 'text' | 'html'

export interface MailContent {
    subject: string
    body: string
    format: MailFormat
}

/** 主题和正文里可以写的 {{name}} */
export interface MailVariable {
    name: string
    label: string
    sample: string
}

/** 面板自动发出的邮件（验证码、到期提醒……）用的模板 */
export interface SystemMailTemplate extends MailContent {
    code: string
    name: string
    variables: MailVariable[]
    /** 改过，和内置的不一样 */
    customized: boolean
}

export interface MailTemplate extends MailContent {
    id: number
    name: string
    updated_at: number
}

export interface MailTemplates {
    system: SystemMailTemplate[]
    custom: MailTemplate[]
    /** 自定义模板和群发邮件能用的变量 */
    variables: MailVariable[]
}

export type MailAudienceScope = 'all' | 'active' | 'inactive' | 'plans' | 'groups'

export interface MailAudience {
    scope: MailAudienceScope
    /** 选中的套餐或权限组 */
    ids: number[]
    verified_only: boolean
}

export interface MailAudienceOptions {
    plans: { id: number; name: string }[]
    groups: { id: number; name: string }[]
}

export interface SaveMailCampaignReq extends MailContent {
    audience: MailAudience
    per_minute: number
}

export type MailCampaignStatus = 'draft' | 'sending' | 'paused' | 'done'

export interface MailCampaign extends SaveMailCampaignReq {
    id: number
    status: MailCampaignStatus
    progress: { total: number; sent: number; failed: number; skipped: number }
    last_error: string | null
    created_at: number
    started_at: number | null
    finished_at: number | null
}

export type MailCampaignAction = 'send' | 'pause' | 'resume' | 'retry'

export type MailLogStatus = 'queued' | 'sending' | 'sent' | 'failed' | 'skipped'

export interface MailLogEntry {
    id: number
    kind: string
    campaign_id: number | null
    username: string | null
    recipient: string
    subject: string
    status: MailLogStatus
    error: string | null
    updated_at: number
}

export interface MailLogPage {
    items: MailLogEntry[]
    total: number
}

export interface MailSubscriber {
    /** 打了码的地址 */
    email: string
    subscribed: boolean
}

// ---- 云主机（IDC） ----

export interface IdcSize {
    cores: number
    memory_mb: number
    disk_gb: number
    /** null 为不限速 */
    rate_mbps: number | null
    /** 每月流量，进出合计；null 为不限 */
    traffic_gb: number | null
    snapshot_limit: number
    /** 长期能用到全部 CPU 的百分之几；null 为全部 */
    cpu_percent: number | null
    disk_iops: number | null
    /** 每秒 MB，读写各算 */
    disk_mbps: number | null
    backup_limit: number
}

export interface IdcSettings {
    /** 到期多少天后自动删除，0 为不删 */
    delete_after_days: number
    /** 流量用完后的限速 */
    throttle_mbps: number
    /** 多少小时没付款就取消订单，0 为不取消 */
    cancel_after_hours: number
    /** 收回的 IP 隔多久才分给别人 */
    ip_rest_hours: number
    /** 拦截对外的 25 端口，单台可以放行 */
    block_smtp: boolean
    /** 连续忙多久才算滥用，按平均值 */
    abuse_minutes: number
    /** 用到自己 CPU 的百分之几，0 为不看 */
    abuse_cpu_percent: number
    /** 上行带宽，0 为不看 */
    abuse_mbps: number
    /** 发现后自动限速 */
    abuse_slow: boolean
    abuse_slow_cpu_percent: number
}

/** 反向解析用的 PowerDNS；地址为空就是没开 */
export interface IdcRdnsSettings {
    url: string
    key_set: boolean
}

export interface IdcClusterView {
    id: number
    agent_id: string
    /** 没有修改权限时为 null */
    token: string | null
    name: string
    region: string
    next_vmid: number
    memory_percent: number
    disk_percent: number
    backup_storage: string | null
    rescue_iso: string | null
    isos: IdcIso[]
    private: IdcPrivateRange | null
    /** 维护中的节点 */
    resting: IdcRest[]
    /** Orris 会的本事，旧版本没有 */
    features: string[]
    /** Orris 有新版本时是版本号 */
    update: string | null
    /** 正在升级 Orris */
    upgrade: { version: string; stuck: boolean } | null
    online: boolean
    agent_version: string | null
    pve_version: string | null
    firewall_enabled: boolean | null
    last_seen_at: number | null
    nodes: {
        name: string
        online: boolean
        uptime_secs: number
        /** 0~1 */
        cpu: number
        cpus: number
        memory_used: number
        memory_total: number
    }[]
    storages: { name: string; node: string; used: number; total: number }[]
    inventory: {
        templates: {
            name: string
            node: string
            vmid: number
            disk_gb: number
            storage: string | null
            /** Orris 自己做的 */
            ours: boolean
        }[]
        storages: { name: string; node: string; kind: string; shared: boolean }[]
        bridges: { name: string; node: string }[]
        backup_storages: { name: string; node: string; kind: string; shared: boolean }[]
        isos: IdcFile[]
        container_templates: IdcFile[]
        /** Orris 会做模板的系统 */
        systems: string[]
        /** Orris 装在哪个节点，旧版本没有 */
        home: string | null
    }
    instances: number
}

/** 集群里不属于某台云主机的任务：做模板、清理残留 */
export interface IdcChoreView {
    id: number
    kind: string
    title: string
    state: 'open' | 'succeeded' | 'failed'
    step: string
    percent: number | null
    error: string
    actor: string
    created_at: number
    finished_at: number | null
}

/** PVE 里有、面板里没有的机器 */
export interface IdcFoundMachine {
    vmid: number
    node: string
    name: string
    container: boolean
    running: boolean
    /** 有 Orris 的记号，但面板不认识：云主机已从面板移除 */
    instance: string | null
    /** 没装完就停下了 */
    unfinished: boolean
    cores: number
    memory_mb: number
    disk_gb: number
    more_disks_gb: number[]
    bridge: string | null
    vlan: number | null
    /** 不能接管的原因 */
    obstacle: 'locked' | 'no_disk' | 'no_card' | 'many_cards' | 'disks' | 'privileged' | 'unknown' | null
    /** 机器上的 IP，id 为 null 表示不在任何 IP 池里 */
    known_addresses: { address: string; id: number | null; free: boolean }[]
}

/** 已经没有云主机的备份 */
export interface IdcLeftBackups {
    instance: string
    vmid: number
    count: number
    bytes: number
    latest: number
}

export interface IdcFoundView {
    machines: IdcFoundMachine[]
    backups: IdcLeftBackups[]
    /** 没有应答的存储 */
    unseen: string[]
}

export interface AdoptIdcMachineReq {
    vmid: number
    username: string
    product_id: number
    /** null 为不指定，之后不能重装 */
    image_id: number | null
    windows: boolean
    name: string
    address_ids: number[]
    expires_at: number | null
}

/** 和面板设置不一样的地方 */
export interface IdcDrift {
    part: 'cores' | 'memory' | 'disk' | 'network' | 'addresses' | 'private' | 'limits' | 'firewall' | 'data_disks'
    wanted: string
    found: string
    /** 面板能不能改回来 */
    repairable: boolean
}

/** 用户可以用来启动的光盘 */
export interface IdcIso {
    id: string
    name: string
}

/** 私有网络：每个用户分到其中一个 VLAN */
export interface IdcPrivateRange {
    bridge: string
    first_vlan: number
    last_vlan: number
}

export interface IdcRest {
    node: string
    /** 正在把上面的云主机迁走 */
    emptying: boolean
    left: number
    stuck: { id: string; name: string; why: string }[]
}

/** PVE 存储里的文件 */
export interface IdcFile {
    id: string
    node: string
    shared: boolean
}

export interface SaveIdcClusterReq {
    name: string
    region: string
    next_vmid: number
    memory_percent: number
    disk_percent: number
    backup_storage: string | null
    rescue_iso: string | null
    isos: IdcIso[]
    private: IdcPrivateRange | null
}

/** 多台共享一个公网 IP，每台分到一段端口 */
export interface IdcNat {
    ip: string
    first_port: number
    ports: number
}

export interface IdcPoolView {
    id: number
    cluster_id: number
    name: string
    family: 4 | 6
    bridge: string
    vlan: number | null
    network: string | null
    gateway: string | null
    nameservers: string[]
    nat: IdcNat | null
    total: number
    used: number
}

export interface SaveIdcPoolReq {
    cluster_id: number
    name: string
    bridge: string
    vlan: number | null
    network: string
    gateway: string
    nameservers: string[]
    nat: IdcNat | null
    addresses: string
}

export interface IdcAddressView {
    id: number
    address: string
    instance_id: string | null
    instance_name: string | null
    nat_port: number | null
    /** 空闲，但在这之前不会自动分给别人 */
    rests_until: number | null
}

export interface SaveIdcImageReq {
    name: string
    template: string
    login: string
    min_disk_gb: number
    enabled: boolean
    /** 容器用的系统，template 是 PVE 上的文件 */
    container: boolean
    windows: boolean
}

export interface IdcImageView extends SaveIdcImageReq {
    id: number
}

/** 流量包 */
export interface IdcPack {
    gb: number
    price_cents: number
}

/** 在售的数据盘：按步长卖 */
export interface IdcDiskOffer {
    step_gb: number
    /** 每个步长的月价 */
    price_cents: number
    /** 单盘上限 */
    max_gb: number
    max_disks: number
    /** 备份时连数据盘一起备份 */
    in_backups: boolean
}

/** 用户能自己对 IPv4 做什么；null 的那项不提供 */
export interface IdcAddressOffer {
    /** 加购一个的月价 */
    price_cents: number | null
    /** 最多加几个 */
    max: number
    /** 换一次的价格，0 为免费 */
    replace_cents: number | null
}

/** 云主机上的一块数据盘 */
export interface IdcInstanceDisk {
    id: string
    gb: number
    /** 月价 */
    price_cents: number
    /** 机器里现在有多大，还没加上时为 0 */
    applied_gb: number
    deleting: boolean
    /** 机器上找不到了 */
    lost: boolean
}

export interface SaveIdcProductReq extends IdcSize {
    cluster_id: number
    name: string
    description: string
    /** 空为全部节点 */
    nodes: string[]
    storage: string | null
    ipv4_pool_id: number | null
    ipv6_pool_id: number | null
    price_cents: number
    currency: string
    billing: PlanBilling
    /** null 为不限 */
    stock: number | null
    enabled: boolean
    container: boolean
    packs: IdcPack[]
    /** null 为不卖 */
    disks: IdcDiskOffer | null
    addresses: IdcAddressOffer | null
    /** 每小时的价格，null 为只能包月 */
    hourly_cents: number | null
    /** 节点故障时在其他节点上自动启动 */
    ha: boolean
}

export interface IdcProductView extends SaveIdcProductReq {
    id: number
    instances: number
    /** 在售，但现在一台也开不出来 */
    full: boolean
}

/** 首页上的在售云主机，不需要登录 */
export interface PublicServerView extends IdcSize {
    id: number
    name: string
    description: string
    region: string
    ipv4: boolean
    ipv6: boolean
    container: boolean
    /** 没有自己的 IPv4，用共享 IP 的几个端口 */
    nat_ports: number | null
    price_cents: number
    currency: string
    billing: PlanBilling
    /** 也能按小时买，从余额扣 */
    hourly_cents: number | null
    /** 节点故障时在其他节点上自动启动 */
    ha: boolean
    sold_out: boolean
}

export interface PublicStoreView {
    products: PublicServerView[]
    /** 可选系统的名称 */
    images: string[]
}

export interface IdcStoreProduct extends PublicServerView {
    /** 买了以后可以加购的数据盘 */
    disks: IdcDiskOffer | null
    addresses: IdcAddressOffer | null
    image_ids: number[]
}

export interface IdcStoreView {
    products: IdcStoreProduct[]
    images: { id: number; name: string; min_disk_gb: number; container: boolean; windows: boolean }[]
}

export interface IdcJobView {
    id: number
    kind: string
    state: 'open' | 'succeeded' | 'failed'
    step: string
    /** 0~100，PVE 没说时为 null */
    percent: number | null
    can_cancel: boolean
    /** 被取消的，state 为 failed */
    cancelled: boolean
    /** 只有管理员看得到 */
    error?: string
    /** 空为系统自动执行 */
    actor: string
    created_at: number
    finished_at: number | null
}

export interface IdcInstanceAddress {
    id: number
    address: string
    /** 附加的地址 */
    extra: boolean
    /** 附加地址的月价 */
    price_cents: number
    rdns: string | null
    /** 共享的公网 IP：first 通向 SSH，下一个通向远程桌面，其余端口号不变 */
    nat: { ip: string; first: number; last: number } | null
}

export interface IdcFirewallRule {
    accept: boolean
    proto: 'any' | 'tcp' | 'udp' | 'icmp'
    ports: string | null
    /** 网段，null 为所有来源 */
    source: string | null
}

export interface IdcFirewall {
    /** 只放行规则允许的 */
    closed: boolean
    rules: IdcFirewallRule[]
}

export interface IdcInstanceView extends IdcSize {
    id: string
    name: string
    status: 'waiting' | 'creating' | 'active' | 'failed' | 'deleting'
    region: string
    product_name: string
    image_id: number | null
    image_name: string
    ips: string[]
    addresses: IdcInstanceAddress[]
    container: boolean
    windows: boolean
    can: ('firewall' | 'backups' | 'rescue' | 'private' | 'rdns')[]
    /** 月价，不含数据盘和附加 IP */
    price_cents: number
    /** 连同数据盘和附加 IP 的月价，续费按它算 */
    monthly_cents: number
    /** 按小时计费时，全部加起来每小时多少；到期时间是已经付到什么时候 */
    hourly_cents: number | null
    currency: string
    billing: PlanBilling
    /** null 为永久 */
    expires_at: number | null
    /** 到期或被管理员停用 */
    suspended: boolean
    held: boolean
    running: boolean
    reboot_required: boolean
    cpu: number | null
    memory_used: number | null
    uptime_secs: number | null
    traffic_used: number
    traffic_reset_at: number | null
    throttled: boolean
    /** 这个月另买的流量 */
    bonus_gb: number
    packs: IdcPack[]
    disks: IdcInstanceDisk[]
    /** 系统里的分区用了多少，系统没有上报时为空 */
    filesystems: { mount: string; used: number; total: number }[]
    /** 现在能加购什么，null 为不能 */
    disk_offer: IdcDiskOffer | null
    address_offer: IdcAddressOffer | null
    /** 可以用来启动的光盘 */
    isos: IdcIso[]
    /** 在私有网络里的地址 */
    private_ip: string | null
    /** 占用过高，被限速了 */
    slowed: boolean
    snapshots: { name: string; description: string; created_at: number }[]
    /** data 为连同数据盘一起备份的 */
    backups: { id: string; created_at: number; bytes: number; data: boolean }[]
    /** 隔几天自动备份，0 为关闭 */
    backup_days: number
    backup_at: number | null
    firewall: IdcFirewall
    rescue: boolean
    auto_renew: boolean
    login: string
    /** 面板生成、用户还没改过的密码 */
    password: string | null
    job: IdcJobView | null
    created_at: number
}

export interface IdcAdminInstanceView extends IdcInstanceView {
    user_id: number
    username: string
    cluster_id: number
    cluster_name: string
    cluster_online: boolean
    product_id: number
    vmid: number | null
    node: string | null
    note: string
    seen_at: number | null
    allow_smtp: boolean
    /** 占用过高 */
    abuse: { cpu: boolean; traffic: boolean; since: number; slowed: boolean } | null
    /** 不做滥用检测 */
    abuse_exempt: boolean
    /** PVE 上已经没有这台 */
    missing: boolean
    /** 在 PVE 里被改过的地方 */
    drift: IdcDrift[]
    /** 上次核对的时间 */
    checked_at: number | null
    can_compare: boolean
    /** 节点故障时在其他节点上自动启动 */
    ha: boolean
    /** 硬盘在共享存储上，Orris 也有权限 */
    can_ha: boolean
}

export interface CreateIdcInstanceReq {
    username: string
    product_id: number
    image_id: number
    name: string
    expires_at: number | null
}

export interface UpdateIdcInstanceReq extends IdcSize {
    price_cents: number
    expires_at: number | null
    held: boolean
    allow_smtp: boolean
    abuse_exempt: boolean
    /** 按小时计费的才有，不含数据盘和附加 IP；null 为不改 */
    hourly_cents: number | null
    ha: boolean
}

export interface IdcOptions {
    auto_renew: boolean
    backup_days: number
}

export type IdcAction =
    | { kind: 'start' | 'shutdown' | 'stop' | 'reboot' | 'reset' }
    | { kind: 'create_backup' | 'end_rescue' }
    /** iso 不填为救援系统 */
    | { kind: 'start_rescue'; iso?: string }
    | { kind: 'restore_backup' | 'delete_backup'; id: string }
    | { kind: 'reinstall'; image_id: number; password: string; ssh_keys: string[] }
    | { kind: 'set_password'; password: string }
    | { kind: 'create_snapshot' | 'rollback_snapshot' | 'delete_snapshot' | 'rename'; name: string }

export interface IdcOrderView {
    id: number
    order_no: string
    user_id: number
    username: string
    kind: 'new' | 'renew' | 'upgrade' | 'traffic' | 'disk' | 'address' | 'replace_address'
    instance_id: string | null
    title: string
    months: number
    amount_cents: number
    currency: string
    payment_provider: string
    provider_trade_no: string | null
    status: 'pending' | 'paid' | 'cancelled' | 'refunded'
    checkout_url: string | null
    payment_instructions: string | null
    created_at: number
    paid_at: number | null
    coupon_code: string | null
    /** 打折卡减掉的 */
    discount_cents: number
    /** 付了款却没开通的原因 */
    problem: string
    refunded_at: number | null
    refunded_to_balance: boolean
}

export interface BuyIdcReq {
    product_id: number
    image_id: number
    name: string
    ssh_keys: string[]
    /** 按小时时填 0 */
    months: number
    /** 按小时计费，从余额扣 */
    hourly?: boolean
    payment_provider: string
    coupon_code?: string
    card_id?: number
}

/** 要买的数据盘；disk 是要扩容的那块，不填为新的一块 */
export interface IdcDiskChoice {
    disk?: string
    gb: number
}

/** 加购一块盘或一个 IP 的价格 */
export interface IdcAddOnQuoteView {
    /** 现在要付的，到期日为止 */
    amount_cents: number
    /** 这一项的月价 */
    price_cents: number
    /** 整台云主机的月价 */
    monthly_cents: number
}

/** 可以升级到的产品 */
export interface IdcUpgradeView extends IdcSize {
    product_id: number
    name: string
    /** 下次续费起的月价 */
    price_cents: number
    /** 按小时计费的才有 */
    hourly_cents: number | null
    /** 现在要补的差价 */
    amount_cents: number
}

/** 给程序用的 API 密钥 */
export interface IdcApiKeyView {
    id: number
    name: string
    /** 开头几位 */
    hint: string
    read_only: boolean
    created_at: number
    last_used_at: number | null
}

export type MetricSpan = 'hour' | 'day' | 'week' | 'month'

/** 一段时间的平均值；关机时为 null */
export interface IdcMetricPoint {
    at: number
    /** 0~1 */
    cpu: number | null
    memory_used: number | null
    /** 以下都是每秒字节数 */
    net_in: number | null
    net_out: number | null
    disk_read: number | null
    disk_write: number | null
}

export interface IdcConsoleView {
    /** WebSocket 地址，只能用一次，很快过期 */
    path: string
    password: string
}

// ---- 余额 ----

export interface BalanceEntry {
    id: number
    currency: string
    /** 付出去时为负 */
    cents: number
    /** 之后还剩多少 */
    balance: number
    kind: 'topup' | 'payment' | 'refund' | 'adjust'
    order_no: string | null
    note: string
    /** 只有管理员看得到 */
    actor: string
    created_at: number
}

export interface BalanceView {
    balances: { currency: string; cents: number }[]
    currencies: string[]
    entries: BalanceEntry[]
}

export interface TopupView {
    order_no: string
    /** 账户已删除时为 null */
    user_id: number | null
    username: string
    amount_cents: number
    currency: string
    payment_provider: string
    provider_trade_no: string | null
    status: 'pending' | 'paid' | 'cancelled'
    checkout_url: string | null
    payment_instructions: string | null
    created_at: number
    paid_at: number | null
}
