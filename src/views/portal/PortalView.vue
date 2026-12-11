<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { RouterLink, useRouter } from 'vue-router'
import RegionFlag from '../../components/machines/RegionFlag.vue'
import PasswordInput from '../../components/auth/PasswordInput.vue'
import FormField from '../../components/ui/FormField.vue'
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
/** 首次数据加载完成：内容渲染完成后再挂 v-reveal，避免布局未稳定时提前触发 */
const ready = ref(false)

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

const avatarChar = computed(() =>
    (user.value?.display_name || user.value?.username || '?').trim().slice(0, 1).toUpperCase(),
)

const usedTraffic = computed(() => (mySub.value ? mySub.value.used_up + mySub.value.used_down : 0))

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
        ready.value = true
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

function scrollToPlans() {
    document.getElementById('plans')?.scrollIntoView({ behavior: 'smooth', block: 'start' })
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
    <div class="brand-tint-bg relative flex min-h-screen flex-col overflow-x-hidden">
        <!-- 背景：与首页 Hero 相同的网格与蓝 / 紫光晕，只铺在页面顶部 -->
        <div class="portal-grid pointer-events-none absolute inset-x-0 top-0 h-[620px]" aria-hidden="true" />
        <div class="portal-blob portal-blob-a" aria-hidden="true" />
        <div class="portal-blob portal-blob-b" aria-hidden="true" />

        <!-- 顶部导航：尺寸与首页一致 -->
        <header class="sticky top-0 z-30 border-b border-base-300/60 bg-base-100/70 backdrop-blur-md">
            <div class="portal-container flex h-[72px] items-center gap-3">
                <RouterLink to="/" class="flex items-center gap-2.5" aria-label="返回 Thorn 首页">
                    <svg viewBox="0 0 24 24" class="h-8 w-8 shrink-0" aria-hidden="true">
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
                    <span class="text-[20px] font-bold tracking-tight">Thorn</span>
                </RouterLink>
                <span class="hidden h-5 w-px bg-base-300 sm:block" aria-hidden="true" />
                <span class="hidden text-[14.5px] text-base-content/55 sm:inline">用户中心</span>

                <div class="ml-auto flex items-center gap-1.5 sm:gap-2">
                    <RouterLink
                        v-if="canAccessAdmin"
                        :to="adminEntryPath"
                        class="hidden h-10 items-center gap-1.5 rounded-xl px-4 text-[14.5px] font-medium text-base-content/75 transition-colors hover:bg-base-content/[0.06] hover:text-base-content md:inline-flex">
                        管理后台
                        <svg
                            viewBox="0 0 24 24"
                            class="h-4 w-4"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.8"
                            aria-hidden="true">
                            <path d="M7 17 17 7M9 7h8v8" stroke-linecap="round" stroke-linejoin="round" />
                        </svg>
                    </RouterLink>
                    <button
                        type="button"
                        class="flex h-10 w-10 items-center justify-center rounded-xl text-base-content/60 transition-colors hover:bg-base-content/[0.06] hover:text-base-content"
                        :title="theme === 'thorn' ? '切换到浅色' : '切换到深色'"
                        :aria-label="theme === 'thorn' ? '切换到浅色主题' : '切换到深色主题'"
                        @click="toggleTheme">
                        <svg
                            v-if="theme === 'thorn'"
                            viewBox="0 0 24 24"
                            class="h-[18px] w-[18px]"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.6"
                            stroke-linecap="round"
                            aria-hidden="true">
                            <circle cx="12" cy="12" r="4" />
                            <path
                                d="M12 3v1.6M12 19.4V21M4.2 4.2l1.1 1.1M18.7 18.7l1.1 1.1M3 12h1.6M19.4 12H21M4.2 19.8l1.1-1.1M18.7 5.3l1.1-1.1" />
                        </svg>
                        <svg
                            v-else
                            viewBox="0 0 24 24"
                            class="h-[18px] w-[18px]"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.6"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true">
                            <path d="M21 12.8A8.5 8.5 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8Z" />
                        </svg>
                    </button>
                    <span class="mx-1 hidden h-6 w-px bg-base-300 sm:block" aria-hidden="true" />
                    <div class="flex items-center gap-2.5">
                        <span
                            class="flex h-9 w-9 items-center justify-center rounded-full bg-primary/12 text-[14px] font-semibold text-primary">
                            {{ avatarChar }}
                        </span>
                        <span class="hidden max-w-[140px] truncate text-[14.5px] font-medium sm:inline">
                            {{ user?.display_name }}
                        </span>
                    </div>
                    <button
                        type="button"
                        class="inline-flex h-10 items-center gap-1.5 rounded-xl px-3 text-[14px] text-base-content/60 transition-colors hover:bg-error/10 hover:text-error"
                        title="退出登录"
                        @click="handleLogout">
                        <svg
                            viewBox="0 0 24 24"
                            class="h-[18px] w-[18px]"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.7"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true">
                            <path
                                d="M14.5 4.5H18A1.5 1.5 0 0 1 19.5 6v12a1.5 1.5 0 0 1-1.5 1.5h-3.5M10 8.5 5.5 12 10 15.5M5.5 12h9" />
                        </svg>
                        <span class="hidden sm:inline">退出</span>
                    </button>
                </div>
            </div>
        </header>

        <main class="portal-container relative z-10 flex flex-1 flex-col gap-6 py-7 sm:py-9">
            <!-- 欢迎区 -->
            <section
                v-reveal="{ y: 10 }"
                class="portal-hero relative overflow-hidden rounded-3xl px-6 py-7 text-white sm:px-9 sm:py-9">
                <div class="portal-hero-grid pointer-events-none absolute inset-0" aria-hidden="true" />
                <div
                    class="pointer-events-none absolute -top-28 -right-20 h-72 w-72 rounded-full border border-white/15"
                    aria-hidden="true" />
                <div
                    class="pointer-events-none absolute -right-8 -bottom-32 h-80 w-80 rounded-full border border-white/10"
                    aria-hidden="true" />

                <div class="relative flex flex-col gap-7 lg:flex-row lg:items-center lg:justify-between">
                    <div class="min-w-0">
                        <span
                            class="inline-flex items-center gap-2 rounded-full bg-white/15 px-3 py-1 text-[13px] font-medium">
                            <span class="h-1.5 w-1.5 rounded-full bg-white" />
                            {{ user?.group_name ?? '用户' }}
                        </span>
                        <h1 class="mt-4 text-[28px] leading-tight font-semibold tracking-tight sm:text-[34px]">
                            {{ user?.display_name ?? '-' }}，欢迎回来
                        </h1>
                        <p class="mt-2.5 text-[14.5px] text-white/80">
                            账号
                            <span class="font-medium text-white">{{ user?.username }}</span>
                            <span v-if="user?.last_login_at">· 最近登录 {{ formatTimeAgo(user.last_login_at) }}</span>
                        </p>
                        <div class="mt-6 flex flex-wrap items-center gap-3">
                            <button
                                type="button"
                                class="inline-flex h-11 items-center gap-2 rounded-xl bg-white px-5 text-[14.5px] font-medium text-[#1d4ed8] shadow-[0_10px_30px_-12px_rgba(15,23,42,0.45)] transition-transform hover:-translate-y-0.5"
                                @click="
                                    genericSubPath
                                        ? copyUrl(
                                              genericSubPath,
                                              copyMode === 'provider' ? '自动识别 Provider' : '自动识别',
                                          )
                                        : scrollToPlans()
                                ">
                                <svg
                                    viewBox="0 0 24 24"
                                    class="h-[18px] w-[18px]"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="1.8"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    aria-hidden="true">
                                    <path d="M9 9h10.5v10.5H9zM4.5 15V4.5H15" />
                                </svg>
                                {{ mySub && genericSubPath ? '复制订阅链接' : '选购套餐' }}
                            </button>
                            <button
                                type="button"
                                class="inline-flex h-11 items-center rounded-xl bg-white/12 px-5 text-[14.5px] font-medium text-white ring-1 ring-white/30 ring-inset transition-colors hover:bg-white/20"
                                @click="scrollToPlans">
                                查看套餐商店
                            </button>
                        </div>
                        <div class="mt-5 flex flex-wrap items-center gap-x-5 gap-y-1 text-[13px] text-white/70">
                            <template v-if="mySub">
                                <span>可用线路 {{ subView?.endpoints.length ?? 0 }} 条</span>
                                <span>支持 {{ subView?.clients.length ?? 0 }} 个客户端</span>
                                <span>
                                    {{
                                        mySub.device_limit ? `可同时在线 ${mySub.device_limit} 台设备` : '设备数量不限'
                                    }}
                                </span>
                            </template>
                            <span v-else>开通套餐后即可获取专属订阅链接与全部线路</span>
                        </div>
                    </div>

                    <!-- 状态概览 -->
                    <div
                        class="grid w-full shrink-0 grid-cols-3 gap-px overflow-hidden rounded-2xl bg-white/15 ring-1 ring-white/20 backdrop-blur-sm lg:w-[460px]">
                        <div class="bg-black/10 px-4 py-4">
                            <div class="text-[12.5px] text-white/70">当前套餐</div>
                            <div class="mt-2 truncate text-[19px] leading-tight font-semibold">
                                {{ mySub?.plan_name ?? '未订阅' }}
                            </div>
                        </div>
                        <div class="bg-black/10 px-4 py-4">
                            <div class="text-[12.5px] text-white/70">到期时间</div>
                            <div class="num mt-2 text-[17px] leading-tight font-semibold">
                                {{ mySub ? formatExpiry(mySub.expires_at) : '—' }}
                            </div>
                        </div>
                        <div class="bg-black/10 px-4 py-4">
                            <div class="text-[12.5px] text-white/70">已用流量</div>
                            <div class="num mt-2 text-[19px] leading-tight font-semibold">
                                {{ mySub ? `${usagePercent}%` : '—' }}
                            </div>
                            <div class="mt-2 h-1.5 overflow-hidden rounded-full bg-white/20">
                                <div
                                    class="h-full rounded-full bg-white transition-all"
                                    :style="{ width: `${usagePercent}%` }" />
                            </div>
                        </div>
                    </div>
                </div>
            </section>

            <div v-if="!ready" class="grid grid-cols-1 gap-6 lg:grid-cols-[minmax(0,1fr)_360px]">
                <div class="flex flex-col gap-6">
                    <div class="portal-card h-[320px] animate-pulse" />
                    <div class="portal-card h-[360px] animate-pulse" />
                </div>
                <div class="flex flex-col gap-6">
                    <div class="portal-card h-[260px] animate-pulse" />
                    <div class="portal-card h-[380px] animate-pulse" />
                </div>
            </div>

            <div v-else class="grid grid-cols-1 gap-6 lg:grid-cols-[minmax(0,1fr)_360px]">
                <!-- 左栏 -->
                <div class="flex min-w-0 flex-col gap-6">
                    <!-- 我的订阅 -->
                    <section v-reveal class="portal-card">
                        <div class="portal-card-head">
                            <div class="flex items-center gap-3">
                                <h2 class="portal-card-title">我的订阅</h2>
                                <span
                                    v-if="mySub"
                                    class="inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[12.5px] font-medium"
                                    :class="
                                        mySub.effective_active ? 'bg-success/10 text-success' : 'bg-error/10 text-error'
                                    ">
                                    <span
                                        class="h-1.5 w-1.5 rounded-full"
                                        :class="mySub.effective_active ? 'bg-success' : 'bg-error'" />
                                    {{ mySub.effective_active ? '正常运行' : mySub.status }}
                                </span>
                            </div>
                            <div v-if="mySub" class="flex items-center gap-1">
                                <button
                                    type="button"
                                    class="rounded-lg px-3 py-1.5 text-[13px] text-base-content/65 transition-colors hover:bg-base-content/[0.06] hover:text-base-content disabled:opacity-40"
                                    :disabled="resettingToken"
                                    @click="handleResetToken(false)">
                                    重置链接
                                </button>
                                <button
                                    type="button"
                                    class="rounded-lg px-3 py-1.5 text-[13px] text-warning transition-colors hover:bg-warning/10 disabled:opacity-40"
                                    :disabled="resettingToken"
                                    @click="handleResetToken(true)">
                                    重置链接与密钥
                                </button>
                            </div>
                        </div>

                        <!-- 未订阅 -->
                        <div v-if="!mySub" class="flex flex-col items-center gap-4 px-6 py-14 text-center">
                            <span
                                class="flex h-14 w-14 items-center justify-center rounded-2xl bg-primary/10 text-primary">
                                <svg
                                    viewBox="0 0 24 24"
                                    class="h-7 w-7"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="1.6"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    aria-hidden="true">
                                    <path d="M4.5 8.5 12 4l7.5 4.5v7L12 20l-7.5-4.5z" />
                                    <path d="M12 12v8M4.5 8.5 12 12l7.5-3.5" />
                                </svg>
                            </span>
                            <div>
                                <div class="text-[16.5px] font-semibold">还没有开通订阅</div>
                                <p class="mt-1.5 text-[14px] text-base-content/60">
                                    选择一款套餐后，这里会出现你的专属订阅链接和可用线路。
                                </p>
                            </div>
                            <button type="button" class="portal-btn-primary mt-1" @click="scrollToPlans">
                                去选购套餐
                            </button>
                        </div>

                        <!-- 已订阅 -->
                        <div v-else class="flex flex-col gap-6 px-6 py-5">
                            <div v-if="genericSubPath && subView" class="flex flex-col gap-3">
                                <div class="flex flex-wrap items-center justify-between gap-2">
                                    <span class="portal-label">订阅链接</span>
                                    <div class="flex rounded-xl bg-base-200 p-1 text-[13px]" role="group">
                                        <button
                                            v-for="m in ['full', 'provider'] as const"
                                            :key="m"
                                            type="button"
                                            class="rounded-lg px-3 py-1 transition-colors"
                                            :class="
                                                copyMode === m
                                                    ? 'bg-base-100 font-medium text-base-content shadow-sm'
                                                    : 'text-base-content/55 hover:text-base-content'
                                            "
                                            :aria-pressed="copyMode === m"
                                            @click="copyMode = m">
                                            {{ m === 'full' ? '完整配置' : '纯节点' }}
                                        </button>
                                    </div>
                                </div>

                                <div
                                    class="flex items-center gap-2 rounded-xl border border-base-300 bg-base-200/50 py-1.5 pr-1.5 pl-4">
                                    <code class="num min-w-0 flex-1 truncate text-[13.5px] text-base-content/85">
                                        {{ fullUrl(genericSubPath) }}
                                    </code>
                                    <button
                                        type="button"
                                        class="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-lg bg-primary px-4 text-[13.5px] font-medium text-primary-content transition-opacity hover:opacity-90"
                                        @click="
                                            copyUrl(
                                                genericSubPath,
                                                copyMode === 'provider' ? '自动识别 Provider' : '自动识别',
                                            )
                                        ">
                                        复制
                                    </button>
                                </div>

                                <p class="text-[13px] leading-relaxed text-base-content/55">
                                    {{
                                        copyMode === 'provider'
                                            ? '纯节点格式，只提供节点列表，规则与策略组需你自己维护。'
                                            : '完整配置会带上模板规则与策略组，导入即用；同一链接会根据客户端 User-Agent 自动适配。'
                                    }}
                                </p>

                                <div class="mt-2 flex flex-col gap-2.5">
                                    <span class="portal-label">按客户端导入</span>
                                    <div class="grid grid-cols-2 gap-2.5 sm:grid-cols-3">
                                        <button
                                            v-for="client in subView.clients"
                                            :key="client.target"
                                            type="button"
                                            class="group flex items-center justify-between gap-2 rounded-xl border border-base-300 bg-base-100 px-3.5 py-3 text-left transition-colors hover:border-primary/40 hover:bg-primary/[0.03]"
                                            @click="copyUrl(clientCopyPath(client), clientCopyLabel(client))">
                                            <span class="min-w-0">
                                                <span class="block text-[14px] leading-snug font-medium">
                                                    {{ client.label }}
                                                </span>
                                                <span class="mt-0.5 block text-[12px] text-base-content/50">
                                                    {{
                                                        copyMode === 'provider' && client.provider_path
                                                            ? 'Provider 格式'
                                                            : client.supports_chain
                                                              ? '支持链式 Relay'
                                                              : '标准订阅'
                                                    }}
                                                </span>
                                            </span>
                                            <svg
                                                viewBox="0 0 24 24"
                                                class="h-4 w-4 shrink-0 text-base-content/30 transition-colors group-hover:text-primary"
                                                fill="none"
                                                stroke="currentColor"
                                                stroke-width="1.8"
                                                stroke-linecap="round"
                                                stroke-linejoin="round"
                                                aria-hidden="true">
                                                <path d="M9 9h10.5v10.5H9zM4.5 15V4.5H15" />
                                            </svg>
                                        </button>
                                    </div>
                                </div>

                                <details
                                    v-if="copyMode === 'provider'"
                                    class="group rounded-xl border border-base-300 bg-base-200/40 px-4 py-3">
                                    <summary
                                        class="cursor-pointer text-[13px] font-medium text-base-content/75 select-none">
                                        各客户端 Provider 接入说明
                                    </summary>
                                    <div
                                        class="mt-2.5 flex flex-col gap-2 text-[12.5px] leading-relaxed text-base-content/70">
                                        <p>
                                            <strong class="text-base-content/90">Mihomo：</strong>
                                            填入
                                            <code class="num">proxy-providers</code>
                                            ；如需隐藏中转跳，把
                                            <code class="num">exclude-filter: '^\[中转\]'</code>
                                            写在
                                            <code class="num">proxy-groups</code>
                                            上（不要写在 provider 上）。
                                        </p>
                                        <p>
                                            <strong class="text-base-content/90">Surge：</strong>
                                            填入
                                            <code class="num">policy-path=</code>
                                            ；含链式 Relay 时不要在同一策略组用
                                            <code class="num">policy-regex-filter</code>
                                            过滤中转。
                                        </p>
                                        <p>
                                            <strong class="text-base-content/90">sing-box：</strong>
                                            仅输出
                                            <code class="num">{"outbounds":[...]}</code>
                                            片段，官方客户端请改用完整配置。
                                        </p>
                                    </div>
                                </details>
                            </div>

                            <div v-if="subView && subView.endpoints.length > 0" class="flex flex-col gap-2.5">
                                <span class="portal-label">
                                    可用线路
                                    <span class="num ml-1 font-normal text-base-content/45">
                                        {{ subView.endpoints.length }}
                                    </span>
                                </span>
                                <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                                    <div
                                        v-for="ep in subView.endpoints"
                                        :key="ep.id"
                                        class="flex items-center gap-3 rounded-xl border border-base-300 bg-base-100 px-4 py-3">
                                        <RegionFlag :code="ep.exit_region" />
                                        <div class="min-w-0 flex-1">
                                            <div class="truncate text-[14px] font-medium">{{ ep.name }}</div>
                                            <div
                                                class="mt-0.5 flex items-center gap-1.5 text-[12px] text-base-content/50">
                                                <span class="uppercase">{{ ep.exit_protocol ?? '-' }}</span>
                                                <span>·</span>
                                                <span>
                                                    {{ ep.mode === 'chain' ? `${ep.hop_count} 跳 Relay` : '直连' }}
                                                </span>
                                                <span v-if="ep.rate_multiplier !== 1">· {{ ep.rate_multiplier }}x</span>
                                            </div>
                                        </div>
                                        <span
                                            class="h-2 w-2 shrink-0 rounded-full"
                                            :class="ep.online ? 'bg-success' : 'bg-error'"
                                            :title="ep.online ? '在线' : '离线'" />
                                    </div>
                                </div>
                            </div>

                            <div class="rounded-xl bg-base-200/60 px-4 py-3.5">
                                <div class="flex flex-wrap items-center justify-between gap-2 text-[13.5px]">
                                    <span class="text-base-content/60">
                                        已用流量
                                        <span class="num ml-1.5 font-medium text-base-content">
                                            {{ formatBytes(usedTraffic) }}
                                        </span>
                                        <span class="mx-1 text-base-content/40">/</span>
                                        <span class="num">
                                            {{
                                                mySub.traffic_limit_bytes
                                                    ? formatBytes(mySub.traffic_limit_bytes)
                                                    : '不限'
                                            }}
                                        </span>
                                    </span>
                                    <span class="text-base-content/60">
                                        可用设备
                                        <span class="num ml-1.5 font-medium text-base-content">
                                            {{ mySub.device_limit ?? '不限' }}
                                        </span>
                                    </span>
                                </div>
                                <div
                                    v-if="mySub.traffic_limit_bytes"
                                    class="mt-2.5 h-1.5 overflow-hidden rounded-full bg-base-content/10">
                                    <div
                                        class="h-full rounded-full bg-primary transition-all"
                                        :style="{ width: `${usagePercent}%` }" />
                                </div>
                            </div>
                        </div>
                    </section>

                    <!-- 套餐商店 -->
                    <section id="plans" v-reveal="{ delay: 60 }" class="portal-card scroll-mt-24">
                        <div class="portal-card-head">
                            <div>
                                <h2 class="portal-card-title">套餐商店</h2>
                                <p class="portal-card-sub">下单开通后即可获取订阅链接</p>
                            </div>
                            <label v-if="paymentProviders.length > 0" class="flex items-center gap-2 text-[13px]">
                                <span class="text-base-content/55">支付方式</span>
                                <select
                                    v-model="selectedProvider"
                                    class="h-9 rounded-lg border border-base-300 bg-base-100 px-2.5 text-[13px] outline-none focus:border-primary/50">
                                    <option v-for="p in paymentProviders" :key="p.code" :value="p.code">
                                        {{ p.name }}
                                    </option>
                                </select>
                            </label>
                        </div>

                        <div v-if="storePlans.length === 0" class="px-6 py-14 text-center">
                            <div class="text-[15.5px] font-semibold">暂未上架套餐</div>
                            <p class="mt-1.5 text-[14px] text-base-content/55">
                                管理员上架后，这里会展示可购买的套餐。
                            </p>
                        </div>

                        <div v-else class="grid grid-cols-1 gap-4 p-5 sm:grid-cols-2 xl:grid-cols-3">
                            <div
                                v-for="(plan, idx) in storePlans"
                                :key="plan.id"
                                v-reveal="{ delay: idx * 70, y: 10 }"
                                class="flex flex-col rounded-2xl border p-5 transition-all hover:-translate-y-0.5 hover:shadow-[0_18px_40px_-24px_rgba(30,64,175,0.45)]"
                                :class="
                                    mySub?.plan_id === plan.id
                                        ? 'border-primary/50 bg-primary/[0.03] ring-1 ring-primary/20'
                                        : 'border-base-300 bg-base-100'
                                ">
                                <div class="flex items-center gap-2">
                                    <span class="truncate text-[16.5px] font-semibold">{{ plan.name }}</span>
                                    <span
                                        v-if="mySub?.plan_id === plan.id"
                                        class="shrink-0 rounded-md bg-primary/10 px-2 py-0.5 text-[11.5px] font-medium text-primary">
                                        当前套餐
                                    </span>
                                </div>
                                <p class="mt-1.5 line-clamp-2 text-[13px] leading-relaxed text-base-content/55">
                                    {{ plan.description || '多客户端订阅 · 支持链式 Relay' }}
                                </p>

                                <div class="mt-4 flex items-baseline gap-1">
                                    <span class="num text-[30px] leading-none font-semibold tracking-tight">
                                        {{ formatPrice(plan.price_cents, plan.currency) }}
                                    </span>
                                    <span class="text-[13px] text-base-content/50">
                                        / {{ plan.duration_days === 0 ? '永久' : `${plan.duration_days} 天` }}
                                    </span>
                                </div>

                                <ul class="mt-4 flex flex-col gap-2 text-[13.5px] text-base-content/75">
                                    <li
                                        v-for="line in [
                                            `流量 ${plan.traffic_limit_bytes ? formatBytes(plan.traffic_limit_bytes) : '不限'}`,
                                            `${plan.endpoint_count} 条可用线路`,
                                            plan.device_limit ? `同时 ${plan.device_limit} 台设备` : '设备数量不限',
                                        ]"
                                        :key="line"
                                        class="flex items-center gap-2">
                                        <svg
                                            viewBox="0 0 24 24"
                                            class="h-4 w-4 shrink-0 text-primary"
                                            fill="none"
                                            stroke="currentColor"
                                            stroke-width="2.2"
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            aria-hidden="true">
                                            <path d="m5 12.5 4.5 4.5L19 7.5" />
                                        </svg>
                                        {{ line }}
                                    </li>
                                </ul>

                                <button
                                    type="button"
                                    class="mt-5 inline-flex h-11 w-full items-center justify-center gap-1.5 rounded-xl text-[14.5px] font-medium transition-all"
                                    :class="
                                        mySub?.plan_id === plan.id
                                            ? 'border border-base-300 bg-base-100 text-base-content/75 hover:border-primary/40 hover:text-primary'
                                            : 'bg-primary text-primary-content hover:opacity-90'
                                    "
                                    :disabled="orderingPlanId === plan.id"
                                    @click="handleBuyPlan(plan)">
                                    <span
                                        v-if="orderingPlanId === plan.id"
                                        class="loading loading-spinner loading-xs" />
                                    {{
                                        mySub?.plan_id === plan.id
                                            ? '续费此套餐'
                                            : plan.price_cents <= 0
                                              ? '免费开通'
                                              : '立即购买'
                                    }}
                                </button>
                            </div>
                        </div>
                    </section>

                    <!-- 我的订单 -->
                    <section v-if="myOrders.length > 0" v-reveal="{ delay: 120 }" class="portal-card">
                        <div class="portal-card-head">
                            <h2 class="portal-card-title">我的订单</h2>
                            <span class="num text-[13px] text-base-content/50">共 {{ myOrders.length }} 笔</span>
                        </div>
                        <div class="flex flex-col divide-y divide-base-300/60">
                            <div
                                v-for="o in myOrders"
                                :key="o.id"
                                class="flex flex-wrap items-center justify-between gap-3 px-6 py-4">
                                <div class="min-w-0">
                                    <div class="flex flex-wrap items-center gap-2">
                                        <span class="truncate text-[14.5px] font-medium">{{ o.plan_name }}</span>
                                        <span
                                            class="rounded-md px-2 py-0.5 text-[12px] font-medium"
                                            :class="
                                                o.status === 'paid'
                                                    ? 'bg-success/10 text-success'
                                                    : o.status === 'pending'
                                                      ? 'bg-warning/10 text-warning'
                                                      : 'bg-base-200 text-base-content/55'
                                            ">
                                            {{
                                                o.status === 'paid'
                                                    ? '已支付'
                                                    : o.status === 'pending'
                                                      ? '待支付'
                                                      : o.status
                                            }}
                                        </span>
                                    </div>
                                    <div class="num mt-1 text-[12.5px] text-base-content/50">{{ o.order_no }}</div>
                                    <div
                                        v-if="o.payment_instructions && o.status === 'pending'"
                                        class="mt-1 text-[13px] text-warning">
                                        {{ o.payment_instructions }}
                                    </div>
                                </div>
                                <div class="flex items-center gap-3">
                                    <span class="num text-[15.5px] font-semibold">
                                        {{ formatPrice(o.amount_cents, o.currency) }}
                                    </span>
                                    <button
                                        v-if="o.status === 'pending'"
                                        type="button"
                                        class="rounded-lg px-3 py-1.5 text-[13px] text-error transition-colors hover:bg-error/10"
                                        @click="handleCancelOrder(o)">
                                        取消
                                    </button>
                                </div>
                            </div>
                        </div>
                    </section>
                </div>

                <!-- 右栏 -->
                <div class="flex flex-col gap-6">
                    <section v-reveal="{ delay: 80 }" class="portal-card p-6">
                        <div class="flex items-center gap-3.5">
                            <span
                                class="flex h-12 w-12 shrink-0 items-center justify-center rounded-full bg-primary/12 text-[18px] font-semibold text-primary">
                                {{ avatarChar }}
                            </span>
                            <div class="min-w-0">
                                <div class="truncate text-[16.5px] font-semibold">{{ user?.display_name }}</div>
                                <span
                                    class="mt-1 inline-block rounded-md bg-base-200 px-2 py-0.5 text-[12px] text-base-content/65">
                                    {{ user?.group_name ?? '-' }}
                                </span>
                            </div>
                        </div>

                        <dl class="mt-5 flex flex-col gap-3 text-[14px]">
                            <div class="flex items-center justify-between gap-3">
                                <dt class="text-base-content/50">账号</dt>
                                <dd class="num truncate text-base-content/90">{{ user?.username }}</dd>
                            </div>
                            <div class="flex items-center justify-between gap-3">
                                <dt class="text-base-content/50">邮箱</dt>
                                <dd class="num truncate text-base-content/90">{{ user?.email || '—' }}</dd>
                            </div>
                            <div class="flex items-center justify-between gap-3">
                                <dt class="text-base-content/50">最近登录</dt>
                                <dd class="text-base-content/90">
                                    {{ user?.last_login_at ? formatTimeAgo(user.last_login_at) : '—' }}
                                </dd>
                            </div>
                            <div class="flex items-center justify-between gap-3">
                                <dt class="text-base-content/50">在线节点</dt>
                                <dd class="num text-base-content/90">
                                    {{ summary?.machines_online ?? 0 }}
                                    <span class="text-base-content/40">/ {{ summary?.machines_total ?? 0 }}</span>
                                </dd>
                            </div>
                        </dl>

                        <RouterLink
                            v-if="canAccessAdmin"
                            :to="adminEntryPath"
                            class="mt-5 flex h-10 w-full items-center justify-center rounded-xl border border-base-300 text-[14px] text-base-content/75 transition-colors hover:border-primary/40 hover:text-primary">
                            进入管理后台
                        </RouterLink>
                    </section>

                    <section v-reveal="{ delay: 140 }" class="portal-card p-6">
                        <h2 class="portal-card-title">账号设置</h2>
                        <p class="portal-card-sub">修改显示名称、邮箱或登录密码</p>

                        <form class="mt-5 flex flex-col gap-4" @submit.prevent="handleSaveProfile">
                            <FormField size="md" label="显示名称" for="prof-name">
                                <input
                                    id="prof-name"
                                    v-model="displayName"
                                    type="text"
                                    autocomplete="nickname"
                                    class="input auth-input w-full"
                                    required />
                            </FormField>
                            <FormField size="md" label="邮箱" for="prof-email">
                                <input
                                    id="prof-email"
                                    v-model="email"
                                    type="email"
                                    autocomplete="email"
                                    class="input auth-input w-full"
                                    placeholder="you@example.com" />
                            </FormField>

                            <div class="mt-1 flex items-center gap-2.5 text-[12.5px] text-base-content/45">
                                <span class="h-px flex-1 bg-base-300" />
                                修改密码（可选）
                                <span class="h-px flex-1 bg-base-300" />
                            </div>

                            <FormField size="md" label="当前密码" for="prof-cur-pw">
                                <PasswordInput
                                    id="prof-cur-pw"
                                    v-model="currentPassword"
                                    placeholder="不改密码请留空" />
                            </FormField>
                            <FormField size="md" label="新密码" for="prof-new-pw">
                                <PasswordInput
                                    id="prof-new-pw"
                                    v-model="newPassword"
                                    autocomplete="new-password"
                                    placeholder="至少 6 个字符" />
                            </FormField>
                            <button type="submit" class="portal-btn-primary mt-1 w-full" :disabled="savingProfile">
                                <span v-if="savingProfile" class="loading loading-spinner loading-xs" />
                                保存修改
                            </button>
                        </form>
                    </section>
                </div>
            </div>
        </main>

        <footer class="relative z-10 py-6 text-center text-[12.5px] text-base-content/45">
            Thorn · Rose Agent 订阅服务
        </footer>
    </div>
</template>

<style scoped>
.portal-container {
    margin-inline: auto;
    width: 100%;
    max-width: 1320px;
    padding-inline: 1.25rem;
}

@media (min-width: 640px) {
    .portal-container {
        padding-inline: 2rem;
    }
}

/* 与首页 Hero 一致的网格底纹，向下渐隐 */
.portal-grid {
    background-image:
        linear-gradient(to right, color-mix(in oklab, var(--color-base-content) 9%, transparent) 1px, transparent 1px),
        linear-gradient(to bottom, color-mix(in oklab, var(--color-base-content) 9%, transparent) 1px, transparent 1px);
    background-size: 56px 56px;
    mask-image: radial-gradient(ellipse 70% 90% at 50% 0%, #000 30%, transparent 75%);
}

.portal-blob {
    position: absolute;
    border-radius: 9999px;
    filter: blur(72px);
    pointer-events: none;
}

.portal-blob-a {
    top: -180px;
    left: 4%;
    width: 520px;
    height: 520px;
    background: color-mix(in oklab, var(--color-primary) 26%, transparent);
}

.portal-blob-b {
    top: -120px;
    right: 2%;
    width: 480px;
    height: 480px;
    background: color-mix(in oklab, #a855f7 18%, transparent);
}

/* 欢迎区：与首页渐变标题同一组蓝 → 靛 → 紫 */
.portal-hero {
    background-image: linear-gradient(120deg, #2563eb 0%, #4f46e5 58%, #7c3aed 100%);
    box-shadow: 0 30px 70px -40px rgb(37 99 235 / 0.75);
}

.portal-hero-grid {
    background-image:
        linear-gradient(to right, rgb(255 255 255 / 0.07) 1px, transparent 1px),
        linear-gradient(to bottom, rgb(255 255 255 / 0.07) 1px, transparent 1px);
    background-size: 44px 44px;
    mask-image: radial-gradient(ellipse 80% 100% at 85% 50%, #000 20%, transparent 70%);
}

.portal-card {
    border: 1px solid color-mix(in oklab, var(--color-base-300) 85%, transparent);
    border-radius: 1rem;
    background-color: var(--color-base-100);
    box-shadow: 0 1px 2px rgb(0 0 0 / 0.04);
}

.portal-card-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    border-bottom: 1px solid color-mix(in oklab, var(--color-base-300) 70%, transparent);
    padding: 1.1rem 1.5rem;
}

.portal-card-title {
    font-size: 17px;
    font-weight: 600;
    letter-spacing: -0.01em;
}

.portal-card-sub {
    margin-top: 0.2rem;
    font-size: 13px;
    color: color-mix(in oklab, var(--color-base-content) 55%, transparent);
}

.portal-label {
    font-size: 13.5px;
    font-weight: 500;
    color: color-mix(in oklab, var(--color-base-content) 75%, transparent);
}

.portal-btn-primary {
    display: inline-flex;
    height: 2.75rem;
    align-items: center;
    justify-content: center;
    gap: 0.4rem;
    border-radius: 0.75rem;
    background-color: var(--color-primary);
    padding-inline: 1.25rem;
    font-size: 14.5px;
    font-weight: 500;
    color: var(--color-primary-content);
    box-shadow: 0 10px 30px -14px rgb(59 130 246 / 0.8);
    transition: opacity 150ms ease;
}

.portal-btn-primary:hover {
    opacity: 0.9;
}

.portal-btn-primary:disabled {
    opacity: 0.6;
}
</style>
