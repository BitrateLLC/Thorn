<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { RouterLink, useRouter } from 'vue-router'
import RegionFlag from '../../components/machines/RegionFlag.vue'
import { useAuth } from '../../composables/useAuth'
import { useTheme } from '../../composables/useTheme'
import { useToast } from '../../composables/useToast'
import { firstAllowedAdminPath } from '../../router'
import type {
    ClientTargetInfo,
    PaymentProviderInfo,
    PortalSubscriptionView,
    PortalSummaryView,
    SubOrderView,
    SubPlanView,
} from '../../shared/api/models'
import { authApi } from '../../shared/api/modules/auth'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'
import { formatBytes, formatTimeAgo } from '../../shared/utils/format'

const router = useRouter()
const { user, canAccessAdmin, hasAdminSession, logout, updateProfile } = useAuth()
const { theme, themes, setTheme } = useTheme()
const { pushToast } = useToast()

const adminEntryPath = computed(() =>
    hasAdminSession.value && user.value ? firstAllowedAdminPath(user.value) : '/admin/login',
)

const summary = ref<PortalSummaryView | null>(null)
const subView = ref<PortalSubscriptionView | null>(null)
const storePlans = ref<SubPlanView[]>([])
const paymentProviders = ref<PaymentProviderInfo[]>([])
const myOrders = ref<SubOrderView[]>([])
const selectedProvider = ref('manual')
const orderingPlanId = ref<number | null>(null)
const resettingToken = ref(false)
const copyMode = ref<'full' | 'provider'>('full')
const loading = ref(true)

const displayName = ref('')
const email = ref('')
const currentPassword = ref('')
const newPassword = ref('')
const savingProfile = ref(false)

const mySub = computed(() => subView.value?.subscription ?? null)

const genericSubPath = computed(() => {
    const base = subView.value?.sub_path
    if (!base) return null
    return copyMode.value === 'provider' ? `${base}?mode=provider` : base
})

const usagePercent = computed(() => {
    const s = mySub.value
    if (!s || !s.traffic_limit_bytes || s.traffic_limit_bytes <= 0) return 0
    return Math.min(100, Math.round(((s.used_up + s.used_down) / s.traffic_limit_bytes) * 100))
})

async function loadAll() {
    loading.value = true
    try {
        const [sumRes, subRes, plansRes, providersRes, ordersRes] = await Promise.allSettled([
            authApi.getPortalSummary(),
            subscriptionApi.getMySubscription(),
            subscriptionApi.listStorePlans(),
            subscriptionApi.listPaymentProviders(),
            subscriptionApi.listMyOrders(),
        ])
        const failed: string[] = []
        const pushErr = (label: string, r: PromiseRejectedResult) => {
            failed.push(`${label}(${r.reason instanceof Error ? r.reason.message : String(r.reason)})`)
        }
        if (sumRes.status === 'fulfilled') {
            summary.value = sumRes.value
            displayName.value = sumRes.value.user.display_name
            email.value = sumRes.value.user.email
        } else {
            pushErr('概览', sumRes)
        }
        if (subRes.status === 'fulfilled') subView.value = subRes.value
        else pushErr('订阅', subRes)
        if (plansRes.status === 'fulfilled') storePlans.value = plansRes.value
        else pushErr('套餐', plansRes)
        if (providersRes.status === 'fulfilled') {
            paymentProviders.value = providersRes.value
            if (providersRes.value.length > 0) {
                selectedProvider.value = providersRes.value[0].code
            }
        } else {
            pushErr('支付渠道', providersRes)
        }
        if (ordersRes.status === 'fulfilled') myOrders.value = ordersRes.value
        else pushErr('订单', ordersRes)
        if (failed.length > 0) {
            pushToast('error', `部分数据拉取失败: ${failed.join('；')}`)
        }
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        loading.value = false
    }
}

function toggleTheme() {
    const other = themes.find((t) => t !== theme.value) ?? 'thorn'
    setTheme(other)
}

function fullUrl(path: string): string {
    return `${window.location.origin}${path}`
}

async function copyUrl(path: string, label: string) {
    try {
        await navigator.clipboard.writeText(fullUrl(path))
        pushToast('success', `已复制 ${label} 订阅链接`)
    } catch {
        pushToast('error', '复制失败，请检查浏览器剪贴板权限')
    }
}

function clientCopyPath(client: ClientTargetInfo): string {
    return copyMode.value === 'provider' && client.provider_path ? client.provider_path : client.path
}

function clientCopyLabel(client: ClientTargetInfo): string {
    return copyMode.value === 'provider' && client.provider_path ? `${client.label} Provider` : client.label
}

async function handleResetToken(rotateCreds: boolean) {
    const msg = rotateCreds
        ? '确定重置订阅链接并更换全部节点连接密钥？重置后需在代理软件中重新拉取订阅。'
        : '确定重置订阅链接？旧链接将立即失效。'
    if (!window.confirm(msg)) return
    resettingToken.value = true
    try {
        await subscriptionApi.resetMyToken(rotateCreds)
        pushToast('success', rotateCreds ? '已重置订阅链接与代理密钥' : '已重置订阅链接')
        await loadAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        resettingToken.value = false
    }
}

async function handleBuyPlan(plan: SubPlanView) {
    orderingPlanId.value = plan.id
    try {
        const order = await subscriptionApi.createMyOrder(plan.id, selectedProvider.value)
        if (order.status === 'paid') {
            pushToast('success', `套餐「${plan.name}」已开通，现在可以导入订阅链接！`)
        } else {
            pushToast('info', order.payment_instructions || `订单 ${order.order_no} 已创建，等待支付确认`)
        }
        await loadAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        orderingPlanId.value = null
    }
}

async function handleCancelOrder(order: SubOrderView) {
    if (!window.confirm(`确定取消待支付订单 ${order.order_no}？`)) return
    try {
        await subscriptionApi.cancelMyOrder(order.order_no)
        pushToast('info', `已取消订单 ${order.order_no}`)
        await loadAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

async function handleSaveProfile() {
    if (!displayName.value.trim()) {
        pushToast('warning', '显示名称不能为空')
        return
    }
    savingProfile.value = true
    try {
        await updateProfile({
            display_name: displayName.value.trim(),
            email: email.value.trim(),
            current_password: currentPassword.value || undefined,
            new_password: newPassword.value || undefined,
        })
        currentPassword.value = ''
        newPassword.value = ''
        pushToast('success', '个人资料已更新')
        await loadAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        savingProfile.value = false
    }
}

async function handleLogout() {
    await logout()
    pushToast('info', '已退出登录')
    void router.replace('/login')
}

function formatPrice(cents: number, currency: string): string {
    if (cents <= 0) return '免费'
    const symbol = currency === 'CNY' ? '¥' : currency === 'USD' ? '$' : `${currency} `
    return `${symbol}${(cents / 100).toFixed(2)}`
}

function formatExpiry(ts: number | null): string {
    if (!ts) return '永久有效'
    return new Date(ts * 1000).toLocaleDateString('zh-CN')
}

onMounted(() => {
    void loadAll()
})
</script>

<template>
    <div class="flex min-h-screen flex-col">
        <!-- 前台顶部栏 -->
        <header class="sticky top-0 z-30 border-b border-base-content/10 bg-base-100/35 backdrop-blur-2xl">
            <div class="mx-auto flex h-13 max-w-6xl items-center gap-3 px-4 sm:px-6">
                <div class="flex items-center gap-2">
                    <svg viewBox="0 0 24 24" class="h-5 w-5 shrink-0" aria-hidden="true">
                        <defs>
                            <linearGradient
                                id="thorn-portal-nav"
                                x1="3.5"
                                y1="2.5"
                                x2="20.5"
                                y2="21.5"
                                gradientUnits="userSpaceOnUse">
                                <stop stop-color="#ffd79a" />
                                <stop offset="1" stop-color="#df7c1e" />
                            </linearGradient>
                        </defs>
                        <path d="M12 1.6 22.4 12 12 22.4 1.6 12Z" fill="url(#thorn-portal-nav)" />
                        <path d="M12 6.2 17.8 12 12 17.8 6.2 12Z" fill="#0c0f14" fill-opacity="0.62" />
                    </svg>
                    <span class="text-[14px] font-semibold tracking-tight">Thorn</span>
                    <span class="chip text-base-content/70">用户门户</span>
                </div>

                <div class="ml-auto flex items-center gap-2">
                    <RouterLink
                        v-if="canAccessAdmin"
                        :to="adminEntryPath"
                        class="btn btn-primary btn-xs h-7 min-h-7 px-2.5 text-[11.5px]">
                        进入管理后台
                    </RouterLink>
                    <button
                        type="button"
                        class="btn btn-ghost btn-xs h-7 min-h-7 px-2 text-[11.5px] font-normal text-base-content/70"
                        @click="toggleTheme">
                        {{ theme === 'thorn' ? '浅色' : '深色' }}
                    </button>
                    <button
                        type="button"
                        class="btn btn-ghost btn-xs h-7 min-h-7 px-2 text-[11.5px] font-normal text-base-content/70 hover:text-error"
                        @click="handleLogout">
                        退出
                    </button>
                </div>
            </div>
        </header>

        <main class="mx-auto flex w-full max-w-6xl flex-1 flex-col gap-5 px-4 py-6 sm:px-6">
            <!-- 欢迎与订阅摘要 -->
            <section class="panel rise flex flex-col gap-4 px-5 py-5 sm:flex-row sm:items-center sm:justify-between">
                <div>
                    <div class="flex flex-wrap items-center gap-2">
                        <h1 class="text-[18px] font-semibold tracking-tight">
                            {{ user?.display_name ?? '-' }}
                        </h1>
                        <span class="chip" :class="user?.group_is_admin ? 'text-primary' : 'text-secondary'">
                            {{ user?.group_name ?? '-' }}
                        </span>
                    </div>
                    <p class="sub mt-1.5">
                        账户
                        <code class="num text-base-content/80">{{ user?.username }}</code>
                        <span v-if="user?.last_login_at">· 最近登录 {{ formatTimeAgo(user.last_login_at) }}</span>
                    </p>
                </div>
                <div class="grid grid-cols-3 gap-4 sm:text-right">
                    <div>
                        <div class="micro">当前订阅</div>
                        <div class="readout mt-1 text-[16px] font-semibold text-primary">
                            {{ mySub?.plan_name ?? '未订阅' }}
                        </div>
                    </div>
                    <div>
                        <div class="micro">可用线路</div>
                        <div class="readout mt-1 text-[18px] font-semibold text-success">
                            {{ subView?.endpoints.length ?? 0 }}
                        </div>
                    </div>
                    <div>
                        <div class="micro">在线节点机</div>
                        <div class="readout mt-1 text-[18px] font-semibold">
                            {{ summary?.machines_online ?? 0 }}
                            <span class="text-[12px] text-base-content/50">/ {{ summary?.machines_total ?? 0 }}</span>
                        </div>
                    </div>
                </div>
            </section>

            <!-- 我的订阅与一键导入 -->
            <section class="panel flex flex-col gap-4 px-5 py-5">
                <div class="flex flex-wrap items-center justify-between gap-2">
                    <div>
                        <h2 class="text-[15px] font-semibold">我的订阅链接</h2>
                        <p class="sub">
                            同一链接支持自动识别 User-Agent，或点击下方各客户端按钮复制专属格式（自动包含链式 Relay 配置）
                        </p>
                    </div>
                    <div class="flex items-center gap-2">
                        <button
                            v-if="mySub"
                            type="button"
                            class="btn btn-ghost btn-xs h-7 min-h-7 px-2.5 text-[11.5px]"
                            :disabled="resettingToken"
                            @click="handleResetToken(false)">
                            重置链接
                        </button>
                        <button
                            v-if="mySub"
                            type="button"
                            class="btn btn-ghost btn-xs h-7 min-h-7 px-2.5 text-[11.5px] text-warning"
                            :disabled="resettingToken"
                            @click="handleResetToken(true)">
                            重置链接与密钥
                        </button>
                    </div>
                </div>

                <div
                    v-if="!mySub"
                    class="rounded-xl border border-dashed border-base-content/15 bg-base-200/30 px-4 py-8 text-center text-[12.5px] text-base-content/65">
                    你尚未开通订阅套餐，请在下方「套餐商店」选购开通后获取专属订阅链接。
                </div>

                <template v-else>
                    <!-- 流量与到期状态条 -->
                    <div class="grid grid-cols-1 gap-3 rounded-xl bg-base-200/45 p-4 sm:grid-cols-3">
                        <div>
                            <div class="micro">订阅状态</div>
                            <div class="mt-1 flex items-center gap-2">
                                <span
                                    class="dot"
                                    :class="mySub.effective_active ? 'dot-live' : 'dot-error'" />
                                <span class="text-[13px] font-medium">
                                    {{ mySub.effective_active ? '正常运行' : mySub.status }}
                                </span>
                            </div>
                        </div>
                        <div>
                            <div class="micro">到期时间</div>
                            <div class="num mt-1 text-[13px] font-medium">{{ formatExpiry(mySub.expires_at) }}</div>
                        </div>
                        <div>
                            <div class="flex items-center justify-between">
                                <span class="micro">流量已用</span>
                                <span class="num text-[11px] text-base-content/75">
                                    {{ formatBytes(mySub.used_up + mySub.used_down) }} /
                                    {{ mySub.traffic_limit_bytes ? formatBytes(mySub.traffic_limit_bytes) : '不限' }}
                                </span>
                            </div>
                            <div v-if="mySub.traffic_limit_bytes" class="mt-2 h-1.5 overflow-hidden rounded-full bg-base-300">
                                <div
                                    class="h-full rounded-full transition-all"
                                    :class="usagePercent >= 90 ? 'bg-error' : 'bg-primary'"
                                    :style="{ width: `${usagePercent}%` }" />
                            </div>
                        </div>
                    </div>

                    <!-- 通用订阅链接 + 各客户端专属链接 -->
                    <div v-if="genericSubPath && subView" class="flex flex-col gap-2.5">
                        <div class="flex flex-wrap items-center justify-between gap-2">
                            <div class="flex gap-1 rounded-lg bg-base-200/75 p-0.5 text-[11px]">
                                <button
                                    type="button"
                                    class="rounded-md px-2.5 py-1 transition-colors"
                                    :class="
                                        copyMode === 'full'
                                            ? 'bg-primary/20 text-primary font-medium'
                                            : 'text-base-content/65 hover:text-base-content'
                                    "
                                    @click="copyMode = 'full'">
                                    完整配置（含模板规则）
                                </button>
                                <button
                                    type="button"
                                    class="rounded-md px-2.5 py-1 transition-colors"
                                    :class="
                                        copyMode === 'provider'
                                            ? 'bg-primary/20 text-primary font-medium'
                                            : 'text-base-content/65 hover:text-base-content'
                                    "
                                    @click="copyMode = 'provider'">
                                    纯节点 Provider（自配规则）
                                </button>
                            </div>
                        </div>

                        <div class="flex flex-wrap items-center gap-2 rounded-lg bg-base-200/55 p-2.5">
                            <code class="num min-w-0 flex-1 truncate text-[12px] text-base-content/85">
                                {{ fullUrl(genericSubPath) }}
                            </code>
                            <button
                                type="button"
                                class="btn btn-primary btn-xs h-7 min-h-7 shrink-0 px-3 text-[11.5px]"
                                @click="
                                    copyUrl(
                                        genericSubPath,
                                        copyMode === 'provider' ? '自动识别 Provider' : '自动识别',
                                    )
                                ">
                                {{ copyMode === 'provider' ? '复制通用 Provider' : '复制通用订阅' }}
                            </button>
                        </div>

                        <div class="flex flex-wrap gap-2">
                            <button
                                v-for="client in subView.clients"
                                :key="client.target"
                                type="button"
                                class="btn btn-sm h-8 min-h-8 gap-1.5 border border-base-content/10 bg-base-200/50 text-[11.5px] font-normal hover:border-primary/40"
                                @click="copyUrl(clientCopyPath(client), clientCopyLabel(client))">
                                <span>
                                    复制 {{ client.label
                                    }}{{ copyMode === 'provider' && client.provider_path ? ' Provider' : '' }}
                                </span>
                                <span
                                    v-if="client.supports_chain"
                                    class="rounded bg-primary/15 px-1 py-0.5 text-[9.5px] text-primary">
                                    支持链式 Relay
                                </span>
                                <span
                                    v-if="copyMode === 'provider' && client.target === 'singbox'"
                                    class="rounded bg-warning/15 px-1 py-0.5 text-[9.5px] text-warning">
                                    仅 JSON 片段
                                </span>
                                <span
                                    v-else-if="copyMode === 'provider' && !client.provider_path"
                                    class="rounded bg-base-300/80 px-1 py-0.5 text-[9.5px] text-base-content/65">
                                    原生纯节点
                                </span>
                            </button>
                        </div>

                        <div
                            v-if="copyMode === 'provider'"
                            class="flex flex-col gap-1 rounded-lg border border-base-content/10 bg-base-200/35 px-3 py-2 text-[11px] leading-relaxed text-base-content/75">
                            <div>
                                <strong class="text-base-content/90">Mihomo：</strong>填入
                                <code class="num">proxy-providers</code> 完整加载节点；如需在策略组隐藏中转跳，请把
                                <code class="num">exclude-filter: '^\[中转\]'</code> 写在
                                <strong class="text-base-content/90">proxy-groups</strong>
                                上（切勿写在 <code class="num">proxy-providers</code> 上，否则中转节点会被丢弃导致链式
                                <code class="num">dialer-proxy</code> 断连）。
                            </div>
                            <div>
                                <strong class="text-base-content/90">Surge：</strong>填入
                                <code class="num">policy-path=</code>。含链式 Relay 时请勿在挂载
                                <code class="num">policy-path</code> 的同一策略组上用
                                <code class="num">policy-regex-filter</code> 过滤
                                <code class="num">[中转]</code>（会导致 <code class="num">underlying-proxy</code>
                                引用失效），建议优先使用「完整配置」，或用独立组完整引入后再被其他组引用。
                            </div>
                            <div>
                                <strong class="text-base-content/90">sing-box：</strong>Provider 模式仅输出纯
                                <code class="num">{"outbounds":[...]}</code> JSON 片段供 Sub-Store /
                                脚本合并；官方 SFA / SFI / SFM 客户端无内置远程 provider，请切回「完整配置」导入。
                            </div>
                        </div>
                    </div>

                    <!-- 套餐内线路清单 -->
                    <div v-if="subView && subView.endpoints.length > 0" class="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3">
                        <div
                            v-for="ep in subView.endpoints"
                            :key="ep.id"
                            class="glass-card flex items-center gap-2.5 px-3.5 py-2.5">
                            <span class="dot shrink-0" :class="ep.online ? 'dot-live' : 'dot-error'" />
                            <div class="min-w-0 flex-1">
                                <div class="truncate text-[12.5px] font-medium text-[color:var(--card-fg)]">
                                    {{ ep.name }}
                                </div>
                                <div class="mt-0.5 flex items-center gap-1.5 text-[10.5px] text-[color:var(--card-fg-soft)]">
                                    <span class="uppercase">{{ ep.exit_protocol ?? '-' }}</span>
                                    <span>·</span>
                                    <span>{{ ep.mode === 'chain' ? `${ep.hop_count} 跳 Relay` : '直连' }}</span>
                                    <span v-if="ep.rate_multiplier !== 1">· {{ ep.rate_multiplier }}x</span>
                                </div>
                            </div>
                            <RegionFlag :code="ep.exit_region" />
                        </div>
                    </div>
                </template>
            </section>

            <div class="grid grid-cols-1 gap-5 lg:grid-cols-3">
                <!-- 左侧：套餐商店 + 我的订单 -->
                <div class="flex flex-col gap-5 lg:col-span-2">
                    <section class="panel flex flex-col gap-3.5 px-5 py-4">
                        <div class="flex flex-wrap items-center justify-between gap-2">
                            <div>
                                <h2 class="text-[14px] font-semibold">套餐商店</h2>
                                <p class="sub">选择适合的订阅套餐，下单开通后即可拉取最新配置</p>
                            </div>
                            <div v-if="paymentProviders.length > 0" class="flex items-center gap-2 text-[11.5px]">
                                <span class="text-base-content/60">支付方式：</span>
                                <select v-model="selectedProvider" class="select select-xs">
                                    <option v-for="p in paymentProviders" :key="p.code" :value="p.code">
                                        {{ p.name }}
                                    </option>
                                </select>
                            </div>
                        </div>

                        <div
                            v-if="storePlans.length === 0"
                            class="py-8 text-center text-[12px] text-base-content/55">
                            管理员暂未上架公开套餐。
                        </div>

                        <div v-else class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                            <div
                                v-for="plan in storePlans"
                                :key="plan.id"
                                class="glass-card flex flex-col gap-3 p-4">
                                <div class="flex items-start justify-between gap-2">
                                    <div>
                                        <div class="text-[14px] font-semibold text-[color:var(--card-fg)]">
                                            {{ plan.name }}
                                        </div>
                                        <p class="mt-0.5 text-[11.5px] text-[color:var(--card-fg-soft)]">
                                            {{ plan.description || '多客户端订阅 · 支持链式 Relay' }}
                                        </p>
                                    </div>
                                    <div class="text-right">
                                        <div class="readout text-[17px] font-semibold text-primary">
                                            {{ formatPrice(plan.price_cents, plan.currency) }}
                                        </div>
                                        <div class="num text-[10.5px] text-[color:var(--card-fg-soft)]">
                                            {{ plan.duration_days === 0 ? '永久' : `${plan.duration_days} 天` }}
                                        </div>
                                    </div>
                                </div>

                                <div class="flex flex-wrap gap-2 text-[11px] text-[color:var(--card-fg-soft)]">
                                    <span class="chip text-[10px]">
                                        流量：{{ plan.traffic_limit_bytes ? formatBytes(plan.traffic_limit_bytes) : '不限' }}
                                    </span>
                                    <span class="chip text-[10px]">线路：{{ plan.endpoint_count }} 条</span>
                                    <span v-if="plan.device_limit" class="chip text-[10px]">
                                        设备：{{ plan.device_limit }} 台
                                    </span>
                                </div>

                                <button
                                    type="button"
                                    class="btn btn-primary btn-sm mt-auto h-8 min-h-8 w-full text-[12px]"
                                    :disabled="orderingPlanId === plan.id"
                                    @click="handleBuyPlan(plan)">
                                    <span
                                        v-if="orderingPlanId === plan.id"
                                        class="loading loading-spinner loading-xs" />
                                    {{ plan.price_cents <= 0 ? '立即免费开通' : '立即下单购买' }}
                                </button>
                            </div>
                        </div>
                    </section>

                    <!-- 我的订单 -->
                    <section v-if="myOrders.length > 0" class="panel flex flex-col gap-3 px-5 py-4">
                        <h2 class="text-[14px] font-semibold">我的订单</h2>
                        <div class="flex flex-col gap-2">
                            <div
                                v-for="o in myOrders"
                                :key="o.id"
                                class="flex flex-wrap items-center justify-between gap-2 rounded-lg bg-base-200/45 px-3.5 py-2.5 text-[12px]">
                                <div>
                                    <div class="flex items-center gap-2">
                                        <span class="num font-medium">{{ o.order_no }}</span>
                                        <span class="text-base-content/75">{{ o.plan_name }}</span>
                                        <span
                                            class="chip text-[10px]"
                                            :class="
                                                o.status === 'paid'
                                                    ? 'text-success'
                                                    : o.status === 'pending'
                                                      ? 'text-warning'
                                                      : 'text-base-content/50'
                                            ">
                                            {{ o.status }}
                                        </span>
                                    </div>
                                    <div v-if="o.payment_instructions && o.status === 'pending'" class="sub mt-1 text-[11px]">
                                        {{ o.payment_instructions }}
                                    </div>
                                </div>
                                <div class="flex items-center gap-2">
                                    <span class="num font-medium">{{ formatPrice(o.amount_cents, o.currency) }}</span>
                                    <button
                                        v-if="o.status === 'pending'"
                                        type="button"
                                        class="act text-error"
                                        @click="handleCancelOrder(o)">
                                        取消
                                    </button>
                                </div>
                            </div>
                        </div>
                    </section>
                </div>

                <!-- 右侧：个人资料 -->
                <div class="flex flex-col gap-5">
                    <section class="panel px-5 py-4">
                        <h2 class="text-[14px] font-semibold">个人资料与密码</h2>
                        <form class="mt-3 flex flex-col gap-3" @submit.prevent="handleSaveProfile">
                            <div>
                                <label class="field-label" for="prof-name">显示名称</label>
                                <input
                                    id="prof-name"
                                    v-model="displayName"
                                    type="text"
                                    class="input input-sm w-full"
                                    required />
                            </div>
                            <div>
                                <label class="field-label" for="prof-email">邮箱</label>
                                <input id="prof-email" v-model="email" type="email" class="input input-sm num w-full" />
                            </div>
                            <div class="border-t border-base-300/60 pt-2.5">
                                <label class="field-label" for="prof-cur-pw">当前密码（修改密码时必填）</label>
                                <input
                                    id="prof-cur-pw"
                                    v-model="currentPassword"
                                    type="password"
                                    autocomplete="current-password"
                                    class="input input-sm w-full"
                                    placeholder="不改密码请留空" />
                            </div>
                            <div>
                                <label class="field-label" for="prof-new-pw">新密码</label>
                                <input
                                    id="prof-new-pw"
                                    v-model="newPassword"
                                    type="password"
                                    autocomplete="new-password"
                                    class="input input-sm w-full"
                                    placeholder="至少 6 位字符" />
                            </div>
                            <button
                                type="submit"
                                class="btn btn-primary btn-sm mt-1 h-8 min-h-8 w-full text-[12px]"
                                :disabled="savingProfile">
                                <span v-if="savingProfile" class="loading loading-spinner loading-xs" />
                                保存资料
                            </button>
                        </form>
                    </section>
                </div>
            </div>
        </main>
    </div>
</template>
