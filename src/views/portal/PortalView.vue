<script setup lang="ts">
import {
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuPortal,
    DropdownMenuRoot,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from 'reka-ui'
import { computed, onMounted, ref } from 'vue'
import { RouterLink, useRoute, useRouter } from 'vue-router'
import AccountPanel from '../../components/portal/AccountPanel.vue'
import OrdersPanel from '../../components/portal/OrdersPanel.vue'
import PlansPanel from '../../components/portal/PlansPanel.vue'
import SubscriptionPanel from '../../components/portal/SubscriptionPanel.vue'
import { useAuth } from '../../composables/useAuth'
import { useTheme } from '../../composables/useTheme'
import { useToast } from '../../composables/useToast'
import { firstAllowedAdminPath } from '../../router'
import type { PaymentProviderInfo, PortalSubscriptionView, SubOrderView, SubPlanView } from '../../shared/api/models'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'

const TABS = [
    { key: 'subscription', label: '订阅', title: '我的订阅' },
    { key: 'plans', label: '套餐', title: '选购套餐' },
    { key: 'orders', label: '订单', title: '我的订单' },
    { key: 'account', label: '账号', title: '账号设置' },
] as const
type TabKey = (typeof TABS)[number]['key']

const route = useRoute()
const router = useRouter()
const { user, canAccessAdmin, hasAdminSession, logout } = useAuth()
const { theme, themes, setTheme } = useTheme()
const { pushToast } = useToast()

/** 当前页签放在地址栏（?tab=plans），刷新和后退都能回到原处 */
const tab = computed(() => TABS.find((t) => t.key === route.query.tab) ?? TABS[0])
const tabLink = (key: TabKey) => ({ path: '/portal', query: key === 'subscription' ? {} : { tab: key } })
const goTab = (key: TabKey) => void router.push(tabLink(key))

const subView = ref<PortalSubscriptionView | null>(null)
const plans = ref<SubPlanView[]>([])
const providers = ref<PaymentProviderInfo[]>([])
const orders = ref<SubOrderView[]>([])
const ready = ref(false)

const pendingOrders = computed(() => orders.value.filter((o) => o.status === 'pending').length)

const avatarChar = computed(() =>
    (user.value?.display_name || user.value?.username || '?').trim().slice(0, 1).toUpperCase(),
)

async function loadAll() {
    const failed: string[] = []
    const load = async <T,>(label: string, request: Promise<T>, apply: (data: T) => void) => {
        try {
            apply(await request)
        } catch (err) {
            failed.push(`${label}(${err instanceof Error ? err.message : String(err)})`)
        }
    }
    await Promise.all([
        load('订阅', subscriptionApi.getMySubscription(), (d) => (subView.value = d)),
        load('套餐', subscriptionApi.listStorePlans(), (d) => (plans.value = d)),
        load('支付渠道', subscriptionApi.listPaymentProviders(), (d) => (providers.value = d)),
        load('订单', subscriptionApi.listMyOrders(), (d) => (orders.value = d)),
    ])
    if (failed.length > 0) pushToast('error', `部分数据拉取失败: ${failed.join('；')}`)
    ready.value = true
}

async function handleOrdered(paid: boolean) {
    await loadAll()
    goTab(paid ? 'subscription' : 'orders')
}

function toggleTheme() {
    setTheme(themes.find((t) => t !== theme.value) ?? 'thorn')
}

function goAdmin() {
    void router.push(hasAdminSession.value && user.value ? firstAllowedAdminPath(user.value) : '/admin/login')
}

async function handleLogout() {
    await logout()
    pushToast('info', '已退出登录')
    void router.replace('/login')
}

onMounted(() => void loadAll())
</script>

<template>
    <div class="brand-tint-bg relative flex min-h-screen flex-col overflow-x-hidden">
        <!-- 背景：与首页 Hero 相同的网格与蓝 / 紫光晕，只铺在页面顶部 -->
        <div class="portal-grid pointer-events-none absolute inset-x-0 top-0 h-[460px]" aria-hidden="true" />
        <div class="portal-blob portal-blob-a" aria-hidden="true" />
        <div class="portal-blob portal-blob-b" aria-hidden="true" />

        <header class="sticky top-0 z-30 border-b border-base-300/60 bg-base-100/80 backdrop-blur-md">
            <div class="portal-container flex flex-wrap items-center gap-x-8">
                <div class="flex h-16 items-center sm:h-[72px]">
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
                </div>

                <!-- 手机上换到第二行 -->
                <nav
                    class="order-last -mx-1 flex w-full gap-1 sm:order-none sm:mx-0 sm:w-auto sm:self-stretch"
                    aria-label="用户中心">
                    <RouterLink
                        v-for="t in TABS"
                        :key="t.key"
                        :to="tabLink(t.key)"
                        class="relative flex h-11 flex-1 items-center justify-center gap-1.5 px-3.5 text-[15px] transition-colors sm:h-auto sm:flex-none"
                        :class="
                            tab.key === t.key
                                ? 'font-medium text-primary after:absolute after:inset-x-3 after:bottom-0 after:h-0.5 after:rounded-full after:bg-primary'
                                : 'text-base-content/65 hover:text-base-content'
                        "
                        :aria-current="tab.key === t.key ? 'page' : undefined">
                        {{ t.label }}
                        <span
                            v-if="t.key === 'orders' && pendingOrders > 0"
                            class="num min-w-5 rounded-full bg-warning/15 px-1.5 text-center text-[12px] leading-5 font-medium text-warning"
                            :title="`${pendingOrders} 笔待支付`">
                            {{ pendingOrders }}
                        </span>
                    </RouterLink>
                </nav>

                <div class="ml-auto flex items-center gap-1.5">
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
                    <DropdownMenuRoot>
                        <DropdownMenuTrigger as-child>
                            <button
                                type="button"
                                class="flex h-11 items-center gap-2.5 rounded-xl px-1.5 transition-colors hover:bg-base-content/[0.06] sm:pr-3"
                                aria-label="账号菜单">
                                <span
                                    class="flex h-9 w-9 items-center justify-center rounded-full bg-primary/12 text-[14.5px] font-semibold text-primary">
                                    {{ avatarChar }}
                                </span>
                                <span class="hidden max-w-[140px] truncate text-[14.5px] font-medium sm:inline">
                                    {{ user?.display_name }}
                                </span>
                            </button>
                        </DropdownMenuTrigger>
                        <DropdownMenuPortal>
                            <DropdownMenuContent
                                align="end"
                                :side-offset="6"
                                class="z-50 w-52 rounded-xl border border-base-300 bg-base-100 p-1.5 text-[14px] shadow-lg">
                                <div class="px-2 pt-1 pb-2">
                                    <div class="truncate font-medium">{{ user?.display_name }}</div>
                                    <div class="truncate text-[13px] text-base-content/55">{{ user?.group_name }}</div>
                                </div>
                                <DropdownMenuSeparator class="mb-1 h-px bg-base-300" />
                                <DropdownMenuItem class="ui-menu-item" @select="goTab('account')">
                                    账号设置
                                </DropdownMenuItem>
                                <DropdownMenuItem v-if="canAccessAdmin" class="ui-menu-item" @select="goAdmin">
                                    管理后台
                                </DropdownMenuItem>
                                <DropdownMenuItem class="ui-menu-item text-error" @select="handleLogout">
                                    退出登录
                                </DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenuPortal>
                    </DropdownMenuRoot>
                </div>
            </div>
        </header>

        <main class="portal-container relative z-10 flex flex-1 flex-col py-8 sm:py-10">
            <h1 class="text-[24px] font-semibold tracking-tight sm:text-[28px]">{{ tab.title }}</h1>

            <div class="mt-6">
                <AccountPanel v-if="tab.key === 'account'" />
                <div v-else-if="!ready" class="flex flex-col gap-5" aria-busy="true">
                    <div class="portal-card h-[180px] animate-pulse" />
                    <div class="portal-card h-[260px] animate-pulse" />
                </div>
                <SubscriptionPanel
                    v-else-if="tab.key === 'subscription'"
                    :view="subView"
                    @browse-plans="goTab('plans')"
                    @changed="loadAll" />
                <PlansPanel
                    v-else-if="tab.key === 'plans'"
                    :plans="plans"
                    :providers="providers"
                    :current-plan-id="subView?.subscription?.plan_id ?? null"
                    @ordered="handleOrdered" />
                <OrdersPanel v-else :orders="orders" @browse-plans="goTab('plans')" @changed="loadAll" />
            </div>
        </main>

        <footer class="relative z-10 py-6 text-center text-[13px] text-base-content/50">
            Thorn · Rose Agent 订阅服务
        </footer>
    </div>
</template>

<style scoped>
.portal-container {
    margin-inline: auto;
    width: 100%;
    max-width: 1080px;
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
</style>
