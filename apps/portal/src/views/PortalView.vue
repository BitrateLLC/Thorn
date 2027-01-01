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
import AnnouncementBanner from '../components/AnnouncementBanner.vue'
import AnnouncementBell from '../components/AnnouncementBell.vue'
import LocaleMenu from '@thorn/ui/LocaleMenu.vue'
import SiteFooter from '../components/SiteFooter.vue'
import AccountPanel from '../components/AccountPanel.vue'
import BalanceCard from '../components/BalanceCard.vue'
import OrdersPanel, { type PortalOrder } from '../components/OrdersPanel.vue'
import ServersPanel from '../components/ServersPanel.vue'
import TicketsPanel from '../components/TicketsPanel.vue'
import PlansPanel from '../components/PlansPanel.vue'
import SubscriptionPanel from '../components/SubscriptionPanel.vue'
import { useAnnouncements } from '../useAnnouncements'
import { loadGifts } from '../gifts'
import { loadBalance } from '../usePayment'
import { useAuth } from '@thorn/shared/useAuth'
import { siteName } from '@thorn/i18n/site'
import { useTheme } from '@thorn/ui/useTheme'
import { useToast } from '@thorn/ui/useToast'
import { useI18n } from '@thorn/i18n'
import { errorText, serverText } from '@thorn/i18n/server'
import type {
    IdcInstanceView,
    IdcOrderView,
    IdcStoreView,
    PaymentProviderInfo,
    PortalSubscriptionView,
    SubOrderView,
    SubPlanView,
    TopupView,
} from '@thorn/api/models'
import { myBalanceApi } from '@thorn/api/balance'
import { myIdcApi } from '@thorn/api/idc'
import { subscriptionApi } from '@thorn/api/subscriptions'
import { orderTitle } from '@thorn/shared/utils/plan'

const TABS = ['subscription', 'plans', 'servers', 'orders', 'tickets', 'account'] as const
type TabKey = (typeof TABS)[number]

const route = useRoute()
const router = useRouter()
const { user, canAccessAdmin, logout } = useAuth()
const { theme, themes, setTheme } = useTheme()
const { pushToast } = useToast()
const { t } = useI18n()
const notices = useAnnouncements('portal')

/** 当前页签放在地址栏（?tab=plans），刷新和后退都能回到原处 */
const tab = computed(() => TABS.find((key) => key === route.query.tab) ?? TABS[0])
const tabLink = (key: TabKey) => ({ path: '/portal', query: key === 'subscription' ? {} : { tab: key } })
const goTab = (key: TabKey) => void router.push(tabLink(key))

const subView = ref<PortalSubscriptionView | null>(null)
const plans = ref<SubPlanView[]>([])
const providers = ref<PaymentProviderInfo[]>([])
const orders = ref<SubOrderView[]>([])
const servers = ref<IdcInstanceView[]>([])
const store = ref<IdcStoreView>({ products: [], images: [] })
const serverOrders = ref<IdcOrderView[]>([])
const topups = ref<TopupView[]>([])
const ready = ref(false)

/** 没有卖云主机、手上也没有时，不显示这一页 */
const tabs = computed(() =>
    TABS.filter((key) => key !== 'servers' || servers.value.length > 0 || store.value.products.length > 0),
)
/** 套餐、云主机的订单和充值，新的在前 */
const allOrders = computed<PortalOrder[]>(() =>
    [
        ...orders.value.map((o) => ({ ...o, kind: 'plan' as const, title: orderTitle(o.plan_name, o.months) })),
        ...serverOrders.value.map((o) => ({ ...o, kind: 'server' as const, title: serverText(o.title) })),
        ...topups.value.map((o) => ({
            ...o,
            kind: 'topup' as const,
            title: t('portal.balance.kind.topup'),
            coupon_code: null,
            discount_cents: 0,
        })),
    ].sort((a, b) => b.created_at - a.created_at),
)

const pendingOrders = computed(() => allOrders.value.filter((o) => o.status === 'pending').length)

const avatarChar = computed(() =>
    (user.value?.display_name || user.value?.username || '?').trim().slice(0, 1).toUpperCase(),
)

/** 云主机这一页的数据；它有自己的推送，变化时只重读这些 */
async function loadServers() {
    const [list, offers, bought] = await Promise.all([myIdcApi.instances(), myIdcApi.store(), myIdcApi.orders()])
    servers.value = list
    store.value = offers
    serverOrders.value = bought
}

async function loadOrders() {
    const [plan, server, topup] = await Promise.all([
        subscriptionApi.listMyOrders(),
        myIdcApi.orders(),
        myBalanceApi.topups(),
        loadBalance(),
        loadGifts(),
    ])
    orders.value = plan
    serverOrders.value = server
    topups.value = topup
}

async function loadAll() {
    const failed: string[] = []
    const load = async <T,>(label: string, request: Promise<T>, apply: (data: T) => void) => {
        try {
            apply(await request)
        } catch (err) {
            failed.push(`${label}(${errorText(err)})`)
        }
    }
    await Promise.all([
        load(t('portal.tab.subscription'), subscriptionApi.getMySubscription(), (d) => (subView.value = d)),
        load(t('portal.tab.plans'), subscriptionApi.listStorePlans(), (d) => (plans.value = d)),
        load(t('portal.providers'), subscriptionApi.listPaymentProviders(), (d) => (providers.value = d)),
        load(t('portal.tab.orders'), loadOrders(), () => undefined),
        load(t('portal.title.servers'), loadServers(), () => undefined),
    ])
    if (failed.length > 0) pushToast('error', t('portal.loadFailed', { msg: failed.join('; ') }))
    ready.value = true
}

/**
 * 从支付平台付完款回来（?tab=orders&order=…）：回调可能比用户晚到几秒，
 * 隔几秒刷新一次订单，直到这笔订单不再是待支付。
 */
async function watchReturnedOrder() {
    const no = typeof route.query.order === 'string' ? route.query.order : ''
    if (!no) return
    void router.replace({ path: '/portal', query: { tab: 'orders' } })
    for (let i = 0; i < 8; i += 1) {
        const order = allOrders.value.find((o) => o.order_no === no)
        if (!order || order.status !== 'pending') {
            if (order?.status === 'paid') {
                pushToast(
                    'success',
                    order.kind === 'topup' ? t('portal.balance.done') : t('portal.pay.done', { name: order.title }),
                )
                await loadAll()
                if (order.kind === 'server') goTab('servers')
            }
            return
        }
        await new Promise((r) => setTimeout(r, 2500))
        try {
            await loadOrders()
        } catch {
            return
        }
    }
    pushToast('info', t('portal.pay.pending'))
}

async function handleOrdered(paid: boolean) {
    await loadAll()
    goTab(paid ? 'subscription' : 'orders')
}

async function handleServerOrdered(paid: boolean) {
    await loadOrders().catch(() => undefined)
    if (!paid) goTab('orders')
}

function toggleTheme() {
    setTheme(themes.find((name) => name !== theme.value) ?? 'thorn')
}

function goAdmin() {
    void router.push('/admin')
}

async function handleLogout() {
    try {
        await logout()
    } catch (err) {
        pushToast('error', errorText(err))
        return
    }
    pushToast('info', t('portal.loggedOut'))
    void router.replace('/login')
}

onMounted(async () => {
    await loadAll()
    await watchReturnedOrder()
})
</script>

<template>
    <div class="brand-tint-bg relative flex min-h-screen flex-col overflow-x-hidden">
        <!-- 与首页相同的浅网格，只铺在页面顶部 -->
        <div class="portal-grid pointer-events-none absolute inset-x-0 top-0 h-[460px]" aria-hidden="true" />

        <header class="sticky top-0 z-30 border-b border-base-300/60 bg-base-100/80 backdrop-blur-md">
            <AnnouncementBanner :notices="notices" />
            <div class="front-container flex flex-wrap items-center gap-x-6 sm:grid sm:grid-cols-[1fr_auto_1fr]">
                <div class="flex h-16 items-center sm:h-[72px]">
                    <RouterLink to="/" class="flex items-center gap-2.5" :aria-label="t('auth.home')">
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
                        <span class="text-[20px] font-bold tracking-tight">{{ siteName }}</span>
                    </RouterLink>
                </div>

                <!-- 手机上换到第二行 -->
                <nav
                    class="order-last -mx-1 flex w-[calc(100%+0.5rem)] gap-1 sm:order-none sm:mx-0 sm:h-full sm:w-auto"
                    :aria-label="t('portal.nav')">
                    <RouterLink
                        v-for="key in tabs"
                        :key="key"
                        :to="tabLink(key)"
                        class="relative flex h-11 flex-1 items-center justify-center gap-1 px-1 text-[15px] whitespace-nowrap transition-colors sm:h-auto sm:flex-none sm:gap-1.5 sm:px-3.5"
                        :class="
                            tab === key
                                ? 'font-medium text-primary after:absolute after:inset-x-1 sm:after:inset-x-3 after:bottom-0 after:h-0.5 after:rounded-full after:bg-primary'
                                : 'text-base-content/65 hover:text-base-content'
                        "
                        :aria-current="tab === key ? 'page' : undefined">
                        {{ t(`portal.tab.${key}`) }}
                        <span
                            v-if="key === 'orders' && pendingOrders > 0"
                            class="num min-w-5 rounded-full bg-warning/15 px-1.5 text-center text-[12px] leading-5 font-medium text-warning"
                            :title="t('portal.pendingOrders', { n: pendingOrders })">
                            {{ pendingOrders }}
                        </span>
                    </RouterLink>
                </nav>

                <div class="ml-auto flex items-center gap-1.5">
                    <AnnouncementBell :notices="notices" />
                    <button
                        type="button"
                        class="flex h-10 w-10 items-center justify-center rounded-xl text-base-content/60 transition-colors hover:bg-base-content/[0.06] hover:text-base-content"
                        :title="t(theme === 'thorn' ? 'topbar.themeToLight' : 'topbar.themeToDark')"
                        :aria-label="t(theme === 'thorn' ? 'topbar.themeToLight' : 'topbar.themeToDark')"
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
                    <LocaleMenu size="md" />
                    <DropdownMenuRoot>
                        <DropdownMenuTrigger as-child>
                            <button
                                type="button"
                                class="flex h-11 items-center gap-2.5 rounded-xl px-1.5 transition-colors hover:bg-base-content/[0.06] sm:pr-3"
                                :aria-label="t('portal.menu')">
                                <span
                                    class="flex h-9 w-9 items-center justify-center rounded-full bg-primary/12 text-[14.5px] font-semibold text-primary">
                                    {{ avatarChar }}
                                </span>
                                <span class="hidden max-w-[140px] truncate text-[14.5px] font-medium md:inline">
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
                                    <div class="truncate text-[13px] text-base-content/55">
                                        {{ serverText(user?.group_name ?? '') }}
                                    </div>
                                </div>
                                <DropdownMenuSeparator class="mb-1 h-px bg-base-300" />
                                <DropdownMenuItem class="ui-menu-item" @select="goTab('account')">
                                    {{ t('portal.title.account') }}
                                </DropdownMenuItem>
                                <DropdownMenuItem v-if="canAccessAdmin" class="ui-menu-item" @select="goAdmin">
                                    {{ t('portal.admin') }}
                                </DropdownMenuItem>
                                <DropdownMenuItem class="ui-menu-item text-error" @select="handleLogout">
                                    {{ t('portal.logout') }}
                                </DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenuPortal>
                    </DropdownMenuRoot>
                </div>
            </div>
        </header>

        <main class="front-container relative z-10 flex flex-1 flex-col py-8 sm:py-10">
            <h1 class="text-[24px] font-semibold tracking-tight sm:text-[28px]">{{ t(`portal.title.${tab}`) }}</h1>

            <div class="mt-6">
                <AccountPanel v-if="tab === 'account'" :servers="tabs.includes('servers')" />
                <div v-else-if="!ready" class="flex flex-col gap-5" aria-busy="true">
                    <div class="portal-card h-[180px] animate-pulse" />
                    <div class="portal-card h-[260px] animate-pulse" />
                </div>
                <SubscriptionPanel
                    v-else-if="tab === 'subscription'"
                    :view="subView"
                    @browse-plans="goTab('plans')"
                    @changed="loadAll" />
                <PlansPanel
                    v-else-if="tab === 'plans'"
                    :plans="plans"
                    :providers="providers"
                    :current="subView?.subscription ?? null"
                    @ordered="handleOrdered" />
                <ServersPanel
                    v-else-if="tab === 'servers'"
                    :servers="servers"
                    :store="store"
                    :providers="providers"
                    :refresh="loadServers"
                    @ordered="handleServerOrdered"
                    @support="goTab('tickets')" />
                <TicketsPanel v-else-if="tab === 'tickets'" />
                <template v-else>
                    <BalanceCard :providers="providers" @changed="loadAll" />
                    <OrdersPanel :orders="allOrders" @browse-plans="goTab('plans')" @changed="loadAll" />
                </template>
            </div>
        </main>

        <SiteFooter class="relative z-10" />
    </div>
</template>

<style scoped>
/* 与首页 Hero 一致的网格底纹，向下渐隐 */
.portal-grid {
    background-image:
        linear-gradient(to right, color-mix(in oklab, var(--color-base-content) 6%, transparent) 1px, transparent 1px),
        linear-gradient(to bottom, color-mix(in oklab, var(--color-base-content) 6%, transparent) 1px, transparent 1px);
    background-size: 56px 56px;
    mask-image: radial-gradient(ellipse 70% 90% at 50% 0%, #000 30%, transparent 75%);
}
</style>
