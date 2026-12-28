<script setup lang="ts">
import { computed, nextTick, onMounted, ref } from 'vue'
import { RouterLink } from 'vue-router'
import AnnouncementBanner from '../components/AnnouncementBanner.vue'
import AnnouncementBell from '../components/AnnouncementBell.vue'
import LinkedText from '../components/LinkedText.vue'
import LocaleMenu from '@thorn/ui/LocaleMenu.vue'
import SiteFooter from '../components/SiteFooter.vue'
import RegionFlag from '@thorn/ui/RegionFlag.vue'
import { useAnnouncements } from '../useAnnouncements'
import { useAuth } from '@thorn/shared/useAuth'
import { siteName } from '@thorn/i18n/site'
import { useTheme } from '@thorn/ui/useTheme'
import { locale, localized, useI18n } from '@thorn/i18n'
import type { PublicFaqView, PublicPlanView, PublicRegionView } from '@thorn/api/models'
import { faqApi } from '@thorn/api/faqs'
import { subscriptionApi } from '@thorn/api/subscriptions'
import { toMbps } from '@thorn/shared/utils/limits'
import { prefersReducedMotion } from '../motion'
import { planPerks, pricePeriod } from '@thorn/shared/utils/plan'
import { formatPrice } from '@thorn/shared/utils/price'

const { theme, themes, setTheme } = useTheme()
const { user } = useAuth()
const { t, tn } = useI18n()
const notices = useAnnouncements('public')

const features = [
    {
        key: 'lines',
        icon: [
            'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18Z',
            'M3 12h18',
            'M12 3c2.4 2.6 3.8 5.7 3.8 9S14.4 18.4 12 21c-2.4-2.6-3.8-5.7-3.8-9S9.6 5.6 12 3Z',
        ],
    },
    {
        key: 'relay',
        icon: ['M5 6.5h6a3.5 3.5 0 0 1 0 7H9a3.5 3.5 0 0 0 0 7h10', 'M17 17.5l-3-3 3-3'],
    },
    {
        key: 'clients',
        icon: ['M4.5 8.5 12 4l7.5 4.5v7L12 20l-7.5-4.5z', 'M12 12v8', 'M4.5 8.5 12 12l7.5-3.5'],
    },
    {
        key: 'usage',
        icon: ['M12 3.5 4.5 7v5c0 4.3 3 7.4 7.5 8.5 4.5-1.1 7.5-4.2 7.5-8.5V7z', 'm9 12 2.2 2.2L15.5 10'],
    },
]

/** 后台上架的套餐、这些套餐里线路的出口地区、常见问题；没有时对应的区块和导航入口都不显示 */
const plans = ref<PublicPlanView[]>([])
const regions = ref<PublicRegionView[]>([])
const faqs = ref<PublicFaqView[]>([])
const lineTotal = computed(() => regions.value.reduce((sum, r) => sum + r.line_count, 0))
/** 地区多到一行放不下时才滚动，否则直接排开 */
const marquee = ref(false)

const regionNames = computed(
    () => new Intl.DisplayNames(locale.value === 'en' ? 'en' : 'zh-CN', { type: 'region', style: 'short' }),
)
function regionName(code: string): string {
    const key = `home.region.${code}`
    const known = t(key)
    if (known !== key) return known
    try {
        return regionNames.value.of(code) ?? code
    } catch {
        return code // 自定义的地区码，不是标准国家代码
    }
}

async function loadShowcase() {
    const [p, r, f] = await Promise.allSettled([
        subscriptionApi.listPublicPlans(),
        subscriptionApi.listPublicRegions(),
        faqApi.listPublic(),
    ])
    if (p.status === 'fulfilled') plans.value = p.value
    if (r.status === 'fulfilled') regions.value = r.value
    if (f.status === 'fulfilled') faqs.value = f.value
    await nextTick()
    // 一行放不下才滚动；系统设置了减少动态效果时换行显示
    const track = document.querySelector<HTMLElement>('.marquee-track')
    if (!track || prefersReducedMotion()) return
    const width = ([...track.children] as HTMLElement[]).reduce((sum, el) => sum + el.offsetWidth + 12, 0)
    marquee.value = width > (track.parentElement?.clientWidth ?? 0)
}

/** 价格和流量是整数时不带小数 */
const trimZeros = (text: string) => text.replace(/\.00(?=\D|$)/, '')

function planLines(p: PublicPlanView): string[] {
    return [
        ...planPerks(p).map(trimZeros),
        ...(p.speed_limit_bps
            ? [t('home.pricing.speed', { n: toMbps(p.speed_limit_bps) })]
            : []),
    ]
}

/** 套餐不足三个时居中，避免一侧留空 */
const planGrid = computed(
    () =>
        ({
            1: 'mx-auto max-w-sm',
            2: 'mx-auto max-w-3xl sm:grid-cols-2',
            4: 'sm:grid-cols-2 lg:grid-cols-4',
        })[plans.value.length] ?? 'sm:grid-cols-2 lg:grid-cols-3',
)

/** 标题逐字入场：中文按字拆，英文按单词拆，避免在单词中间换行 */
const titleLines = computed(() => {
    let order = 0
    return ['home.title1', 'home.title2'].map((key) =>
        (locale.value === 'en' ? t(key).split(/(\s+)/) : [...t(key)]).map((text) => ({ text, order: order++ })),
    )
})

onMounted(loadShowcase)

function toggleTheme() {
    const other = themes.find((t) => t !== theme.value) ?? 'thorn'
    setTheme(other)
}

const isLoggedIn = computed(() => Boolean(user.value))
</script>

<template>
    <div class="brand-tint-bg relative flex min-h-screen flex-col">
        <!-- Hero -->
        <section class="landing-hero relative flex min-h-[100svh] flex-col overflow-hidden">
            <div class="hero-grid pointer-events-none absolute inset-0" aria-hidden="true" />

            <!-- 导航 -->
            <header class="relative z-20">
                <AnnouncementBanner :notices="notices" />
                <div class="front-container relative flex h-[72px] items-center">
                    <RouterLink to="/" class="flex items-center gap-2.5">
                        <svg viewBox="0 0 24 24" class="h-8 w-8 shrink-0" aria-hidden="true">
                            <defs>
                                <linearGradient
                                    id="thorn-home-mark"
                                    x1="3.5"
                                    y1="2.5"
                                    x2="20.5"
                                    y2="21.5"
                                    gradientUnits="userSpaceOnUse">
                                    <stop stop-color="#ffd79a" />
                                    <stop offset="1" stop-color="#df7c1e" />
                                </linearGradient>
                            </defs>
                            <path d="M12 1.6 22.4 12 12 22.4 1.6 12Z" fill="url(#thorn-home-mark)" />
                            <path d="M12 6.2 17.8 12 12 17.8 6.2 12Z" fill="#0c0f14" fill-opacity="0.62" />
                        </svg>
                        <span class="text-[20px] font-bold tracking-tight">{{ siteName }}</span>
                    </RouterLink>

                    <nav class="absolute left-1/2 hidden -translate-x-1/2 items-center gap-1.5 md:flex">
                        <a href="#features" class="landing-nav-link">{{ t('home.nav.features') }}</a>
                        <a v-if="regions.length" href="#regions" class="landing-nav-link">
                            {{ t('home.nav.regions') }}
                        </a>
                        <a v-if="plans.length" href="#pricing" class="landing-nav-link">
                            {{ t('home.nav.pricing') }}
                        </a>
                        <a v-if="faqs.length" href="#faq" class="landing-nav-link">{{ t('home.nav.faq') }}</a>
                    </nav>

                    <div class="ml-auto flex items-center gap-2">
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
                        <template v-if="!isLoggedIn">
                            <RouterLink
                                to="/login"
                                class="hidden h-10 items-center rounded-xl px-4 text-[14.5px] font-medium text-base-content/75 transition-colors hover:bg-base-content/[0.06] hover:text-base-content sm:inline-flex">
                                {{ t('home.login') }}
                            </RouterLink>
                            <!-- 窄屏放不下，正下方就有同样的按钮 -->
                            <RouterLink
                                to="/register"
                                class="hidden h-10 items-center gap-1.5 rounded-xl bg-primary px-5 text-[14.5px] whitespace-nowrap font-medium text-primary-content shadow-[0_10px_30px_-14px_rgba(59,130,246,0.8)] transition-opacity hover:opacity-90 sm:inline-flex">
                                {{ t('home.register') }}
                                <svg
                                    viewBox="0 0 24 24"
                                    class="h-3.5 w-3.5"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="2"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    aria-hidden="true">
                                    <path d="M5 12h13M13 6.5 18.5 12 13 17.5" />
                                </svg>
                            </RouterLink>
                        </template>
                    </div>
                </div>
            </header>

            <!-- Hero 内容：左文案 + 右订阅卡片，整体在 75% 容器内 -->
            <div
                class="front-container relative z-10 flex flex-1 flex-col items-center justify-center gap-12 py-10 lg:flex-row lg:items-center lg:justify-between lg:gap-14">
                <div class="max-w-xl text-center lg:text-left">
                    <span
                        class="hero-badge inline-flex items-center gap-2 rounded-full border border-base-300/80 bg-base-100/70 px-3.5 py-1.5 text-[12.5px] font-medium text-base-content/70"
                        :class="{ invisible: !regions.length }">
                        <span class="relative flex h-1.5 w-1.5">
                            <span
                                class="absolute inline-flex h-full w-full animate-ping rounded-full bg-success opacity-70" />
                            <span class="relative inline-flex h-1.5 w-1.5 rounded-full bg-success" />
                        </span>
                        {{ tn('home.badge', regions.length) }}
                    </span>

                    <h1
                        :key="locale"
                        class="mt-6 text-[38px] leading-[1.12] font-semibold tracking-tight sm:text-[52px] lg:text-[56px]">
                        <template v-for="(line, n) in titleLines" :key="n">
                            <br v-if="n" />
                            <span :class="{ 'text-primary': n }">
                                <template v-for="c in line" :key="c.order">
                                    <span v-if="c.text.trim()" class="hero-char" :style="{ '--i': c.order }">{{
                                        c.text
                                    }}</span>
                                    <template v-else>{{ c.text }}</template>
                                </template>
                            </span>
                        </template>
                    </h1>

                    <p class="hero-sub mt-5 text-[15px] leading-relaxed text-base-content/65 sm:text-[16.5px]">
                        {{ t('home.sub') }}
                    </p>

                    <div class="mt-8 flex flex-wrap items-center justify-center gap-2.5 lg:justify-start">
                        <RouterLink
                            :to="isLoggedIn ? '/portal' : '/register'"
                            class="hero-cta-item inline-flex h-12 items-center gap-2 rounded-xl bg-primary px-7 text-[15px] font-medium text-primary-content shadow-[0_10px_30px_-12px_rgba(59,130,246,0.7)] transition-transform hover:-translate-y-0.5">
                            <svg
                                viewBox="0 0 24 24"
                                class="h-4 w-4"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="1.8"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true">
                                <path
                                    v-if="isLoggedIn"
                                    d="M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8ZM4.5 20a7.5 7.5 0 0 1 15 0" />
                                <path v-else d="M12 4.5v15M4.5 12h15" />
                            </svg>
                            {{ t(isLoggedIn ? 'home.userCenter' : 'home.registerNow') }}
                        </RouterLink>
                        <RouterLink
                            v-if="!isLoggedIn"
                            to="/login"
                            class="hero-cta-item inline-flex h-12 items-center gap-2 rounded-xl border border-base-300 bg-base-100 px-7 text-[15px] font-medium text-base-content/80 transition-colors hover:border-primary/40 hover:text-primary">
                            <svg
                                viewBox="0 0 24 24"
                                class="h-4 w-4"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="1.8"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true">
                                <path
                                    d="M9.5 4.5H6a1.5 1.5 0 0 0-1.5 1.5v12A1.5 1.5 0 0 0 6 19.5h3.5M14 8.5 18.5 12 14 15.5M18.5 12h-9" />
                            </svg>
                            {{ t('home.loginAccount') }}
                        </RouterLink>
                    </div>

                    <p class="hero-trust mt-7 text-[12.5px] text-base-content/45">
                        {{ t('home.trust') }}
                    </p>
                </div>

                <!-- 产品预览卡 -->
                <div class="preview-wrap w-full max-w-[440px]">
                    <div
                        class="preview-card rounded-2xl border border-base-300 bg-base-100 p-5 shadow-[0_24px_60px_-36px_rgba(15,23,42,0.35)]">
                        <div class="flex items-center justify-between">
                            <div class="flex items-center gap-2">
                                <span class="h-1.5 w-1.5 rounded-full bg-success" />
                                <span class="text-[12.5px] font-medium">{{ t('home.card.status') }}</span>
                            </div>
                            <span class="rounded bg-primary/10 px-2 py-0.5 text-[10.5px] font-medium text-primary">
                                {{ t('home.card.plan') }}
                            </span>
                        </div>

                        <div class="mt-3.5 rounded-lg bg-base-200/60 px-3 py-2.5">
                            <div class="flex items-center justify-between text-[11px] text-base-content/55">
                                <span>{{ t('home.card.usage') }}</span>
                                <span class="num">128 GB / 500 GB</span>
                            </div>
                            <div class="mt-1.5 h-1.5 overflow-hidden rounded-full bg-base-300">
                                <div class="h-full rounded-full bg-primary" style="width: 26%" />
                            </div>
                        </div>

                        <div v-if="regions.length" class="mt-3.5 flex flex-col gap-1.5">
                            <div
                                v-for="(r, i) in regions.slice(0, 6)"
                                :key="r.code"
                                :style="{ '--i': i }"
                                class="preview-row flex items-center gap-2.5 rounded-lg border border-base-300/70 bg-base-100 px-3 py-2.5">
                                <RegionFlag :code="r.code" />
                                <span class="min-w-0 flex-1 truncate text-[12px] font-medium">
                                    {{ regionName(r.code) }}
                                </span>
                                <span class="num text-[11px] text-base-content/55">
                                    {{ tn('home.card.lines', r.line_count) }}
                                </span>
                            </div>
                        </div>

                        <div class="mt-3.5 flex items-center justify-between text-[11px] text-base-content/50">
                            <span>{{ regions.length ? tn('home.card.lines', lineTotal) : '' }}</span>
                            <span class="inline-flex items-center gap-1 font-medium text-primary">
                                {{ t('home.card.copy') }}
                                <svg
                                    viewBox="0 0 24 24"
                                    class="h-3 w-3"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="2"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    aria-hidden="true">
                                    <path d="M5 12h13M13 6.5 18.5 12 13 17.5" />
                                </svg>
                            </span>
                        </div>
                    </div>
                </div>
            </div>

            <!-- 向下滚动提示 -->
            <a
                href="#features"
                class="absolute bottom-5 left-1/2 z-10 flex -translate-x-1/2 flex-col items-center gap-1 text-base-content/30 transition-colors hover:text-base-content/60"
                :aria-label="t('home.scroll')">
                <span class="text-[10.5px] tracking-[0.16em] uppercase">Scroll</span>
                <svg
                    viewBox="0 0 24 24"
                    class="h-4 w-4 animate-bounce"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.8"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    aria-hidden="true">
                    <path d="m6 9.5 6 6 6-6" />
                </svg>
            </a>
        </section>

        <!-- 功能 -->
        <section id="features" class="landing-section scroll-mt-16">
            <div class="front-container">
                <div v-reveal class="max-w-2xl">
                    <p class="landing-eyebrow">{{ t('home.features.eyebrow') }}</p>
                    <h2 class="mt-3 text-[26px] leading-tight font-semibold tracking-tight sm:text-[32px]">
                        {{ t('home.features.title') }}
                    </h2>
                    <p class="mt-2.5 text-[13.5px] leading-relaxed text-base-content/55">
                        {{ t('home.features.sub') }}
                    </p>
                </div>

                <div class="mt-9 grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
                    <div
                        v-for="(f, i) in features"
                        :key="f.key"
                        v-reveal="i * 90"
                        class="group rounded-2xl border border-base-300 bg-base-100 p-5 transition-[translate,border-color,box-shadow] hover:-translate-y-1 hover:border-primary/30 hover:shadow-[0_20px_50px_-32px_rgba(0,0,0,0.4)]">
                        <span class="flex h-10 w-10 items-center justify-center rounded-xl bg-primary/10 text-primary">
                            <svg
                                viewBox="0 0 24 24"
                                class="h-5 w-5"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="1.6"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true">
                                <path v-for="(d, k) in f.icon" :key="k" :d="d" />
                            </svg>
                        </span>
                        <h3 class="mt-4 text-[14.5px] font-semibold">{{ t(`home.feature.${f.key}`) }}</h3>
                        <p class="mt-2 text-[12.5px] leading-relaxed text-base-content/55">
                            {{ t(`home.feature.${f.key}.desc`) }}
                        </p>
                    </div>
                </div>
            </div>
        </section>

        <!-- 地区滚动带 -->
        <section v-if="regions.length" id="regions" class="landing-section scroll-mt-16 py-0!">
            <div class="front-container py-10">
                <div v-reveal class="flex flex-wrap items-end justify-between gap-3">
                    <div>
                        <p class="landing-eyebrow">{{ t('home.regions.eyebrow') }}</p>
                        <h2 class="mt-2 text-[22px] font-semibold tracking-tight sm:text-[26px]">
                            {{ tn('home.regions.title', regions.length) }}
                        </h2>
                    </div>
                    <p class="text-[12px] text-base-content/45">
                        {{ t('home.regions.sub') }}
                    </p>
                </div>
            </div>

            <div class="front-container pb-10">
                <div class="relative overflow-hidden" :class="{ 'marquee-mask': marquee }">
                    <div
                        class="marquee-track flex items-center gap-3"
                        :class="marquee ? 'w-max pr-3' : 'flex-wrap'">
                        <template v-for="round in marquee ? 2 : 1" :key="round">
                            <div
                                v-for="r in regions"
                                :key="`${round}-${r.code}`"
                                class="flex shrink-0 items-center gap-2 rounded-full border border-base-300 bg-base-100 px-3.5 py-2">
                                <RegionFlag :code="r.code" />
                                <span class="text-[12.5px] text-base-content/75">{{ regionName(r.code) }}</span>
                            </div>
                        </template>
                    </div>
                </div>
            </div>
        </section>

        <!-- 套餐 -->
        <section v-if="plans.length" id="pricing" class="landing-section scroll-mt-16">
            <div class="front-container">
                <div v-reveal class="text-center">
                    <p class="landing-eyebrow">{{ t('home.pricing.eyebrow') }}</p>
                    <h2 class="mt-3 text-[26px] leading-tight font-semibold tracking-tight sm:text-[32px]">
                        {{ t('home.pricing.title') }}
                    </h2>
                    <p class="mt-2.5 text-[13.5px] text-base-content/55">{{ t('home.pricing.sub') }}</p>
                </div>

                <div class="mt-9 grid grid-cols-1 gap-4" :class="planGrid">
                    <div
                        v-for="(plan, i) in plans"
                        :key="plan.id"
                        v-reveal="(i % 4) * 90"
                        class="flex min-w-0 flex-col rounded-2xl border border-base-300 bg-base-100 p-6 transition-[translate] hover:-translate-y-1">
                        <h3 class="truncate text-[15px] font-semibold">{{ plan.name }}</h3>
                        <p class="mt-1 line-clamp-2 text-[12px] leading-relaxed text-base-content/50">
                            {{ plan.description || t('portal.plan.defaultDesc') }}
                        </p>
                        <div class="mt-5 flex flex-wrap items-baseline gap-1">
                            <span class="text-[32px] leading-none font-semibold tracking-tight">
                                {{ trimZeros(formatPrice(plan.price_cents, plan.currency)) }}
                            </span>
                            <span class="text-[12px] text-base-content/45">
                                / {{ pricePeriod(plan) }}
                            </span>
                        </div>
                        <ul class="mt-5 mb-6 flex flex-col gap-2 text-[12.5px] text-base-content/65">
                            <li v-for="line in planLines(plan)" :key="line" class="flex items-center gap-2">
                                <svg
                                    viewBox="0 0 24 24"
                                    class="h-4 w-4 shrink-0 text-success"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="2"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    aria-hidden="true">
                                    <path d="m5 12.5 4.5 4.5L19 7.5" />
                                </svg>
                                {{ line }}
                            </li>
                        </ul>
                        <RouterLink
                            :to="
                                isLoggedIn
                                    ? '/portal?tab=plans'
                                    : { path: '/register', query: { redirect: '/portal?tab=plans' } }
                            "
                            class="mt-auto inline-flex h-10 items-center justify-center rounded-xl bg-primary text-[13px] font-medium text-primary-content transition-opacity hover:opacity-90">
                            {{ t('home.pricing.start') }}
                        </RouterLink>
                    </div>
                </div>
            </div>
        </section>

        <!-- FAQ -->
        <section v-if="faqs.length" id="faq" class="landing-section scroll-mt-16">
            <div class="front-container">
                <div v-reveal class="text-center">
                    <p class="landing-eyebrow">{{ t('home.nav.faq') }}</p>
                    <h2 class="mt-3 text-[26px] font-semibold tracking-tight sm:text-[30px]">
                        {{ t('home.faq.title') }}
                    </h2>
                </div>

                <div class="mt-8 flex flex-col gap-2.5">
                    <details
                        v-for="(item, i) in faqs"
                        :key="item.id"
                        v-reveal="Math.min(i, 4) * 70"
                        class="faq-item group rounded-xl border border-base-300 bg-base-100 px-4 py-3.5">
                        <summary
                            class="flex cursor-pointer items-center justify-between gap-3 text-[13.5px] font-medium select-none">
                            {{ localized(item.question, item.question_en) }}
                            <svg
                                viewBox="0 0 24 24"
                                class="faq-chevron h-4 w-4 shrink-0 text-base-content/35"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="1.8"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true">
                                <path d="m6 9.5 6 6 6-6" />
                            </svg>
                        </summary>
                        <p class="mt-2.5 text-[12.5px] leading-relaxed text-base-content/55">
                            <LinkedText :text="localized(item.answer, item.answer_en)" />
                        </p>
                    </details>
                </div>
            </div>
        </section>

        <!-- 底部 CTA -->
        <section class="landing-section">
            <div class="front-container">
                <div
                    v-reveal
                    class="relative overflow-hidden rounded-3xl px-6 py-12 text-center text-white sm:px-10 sm:py-16"
                    style="background-image: linear-gradient(135deg, #3b82f6 0%, #2563eb 52%, #1d4ed8 100%)">
                    <div
                        class="pointer-events-none absolute -top-24 -right-10 h-64 w-64 rounded-full border border-white/15" />
                    <div
                        class="pointer-events-none absolute -bottom-28 -left-10 h-72 w-72 rounded-full border border-white/10" />
                    <h2 class="relative text-[26px] leading-tight font-semibold tracking-tight sm:text-[32px]">
                        {{ t('home.cta.title') }}
                    </h2>
                    <p class="relative mx-auto mt-3 max-w-xl text-[13.5px] text-white/75">
                        {{ t('home.cta.sub') }}
                    </p>
                    <div class="relative mt-7 flex flex-wrap items-center justify-center gap-2.5">
                        <RouterLink
                            :to="isLoggedIn ? '/portal' : '/register'"
                            class="inline-flex h-11 items-center rounded-xl bg-white px-6 text-[14px] font-medium text-[#1d4ed8] transition-transform hover:-translate-y-0.5">
                            {{ t(isLoggedIn ? 'home.userCenter' : 'home.register') }}
                        </RouterLink>
                        <RouterLink
                            v-if="!isLoggedIn"
                            to="/login"
                            class="inline-flex h-11 items-center rounded-xl bg-white/12 px-6 text-[14px] font-medium text-white ring-1 ring-white/25 ring-inset transition-colors hover:bg-white/20">
                            {{ t('home.loginAccount') }}
                        </RouterLink>
                    </div>
                </div>
            </div>
        </section>

        <SiteFooter />
    </div>
</template>

<style scoped>
.hero-grid {
    background-image:
        linear-gradient(to right, color-mix(in oklab, var(--color-base-content) 6%, transparent) 1px, transparent 1px),
        linear-gradient(to bottom, color-mix(in oklab, var(--color-base-content) 6%, transparent) 1px, transparent 1px);
    background-size: 56px 56px;
    mask-image: radial-gradient(ellipse 75% 70% at 50% 0%, #000 20%, transparent 75%);
    -webkit-mask-image: radial-gradient(ellipse 75% 70% at 50% 0%, #000 20%, transparent 75%);
}

/* 动画只动 transform / translate / opacity，由浏览器的合成线程播放，不占主线程 */
.hero-badge,
.hero-char,
.hero-sub,
.hero-cta-item,
.hero-trust,
.preview-card,
.preview-row {
    animation: enter 600ms cubic-bezier(0.215, 0.61, 0.355, 1) backwards;
}

.hero-char {
    display: inline-block;
    --from: translateY(24px) rotate(6deg);
    animation-delay: calc(200ms + var(--i) * 32ms);
}

.hero-sub {
    animation-delay: 650ms;
}

.hero-cta-item {
    animation-delay: 850ms;
}

.hero-cta-item + .hero-cta-item {
    animation-delay: 950ms;
}

.hero-trust {
    --from: none;
    animation-delay: 1150ms;
}

.preview-card {
    --from: translateY(32px) scale(0.96) rotate(1.5deg);
    animation-duration: 900ms;
    animation-delay: 700ms;
}

.preview-row {
    --from: translateX(22px);
    animation-delay: calc(var(--i) * 60ms);
}

@keyframes enter {
    from {
        opacity: 0;
        transform: var(--from, translateY(16px));
    }
}

.preview-wrap {
    animation: float 4s ease-in-out infinite alternate;
}

@keyframes float {
    to {
        translate: 0 9px;
    }
}

.marquee-mask .marquee-track {
    animation: marquee 34s linear infinite;
}

@keyframes marquee {
    to {
        transform: translateX(-50%);
    }
}

.landing-section {
    padding-block: 72px;
}

.landing-eyebrow {
    font-size: 11.5px;
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: color-mix(in oklab, var(--color-primary) 85%, var(--color-base-content));
}

.landing-nav-link {
    border-radius: 10px;
    padding: 8px 14px;
    font-size: 15px;
    font-weight: 500;
    color: color-mix(in oklab, var(--color-base-content) 70%, transparent);
    transition:
        background-color 150ms ease,
        color 150ms ease;
}

.landing-nav-link:hover {
    background-color: color-mix(in oklab, var(--color-base-content) 6%, transparent);
    color: var(--color-base-content);
}

.marquee-mask {
    mask-image: linear-gradient(to right, transparent, #000 140px, #000 calc(100% - 140px), transparent);
}

.faq-chevron {
    transition: transform 200ms ease;
}

.faq-item[open] .faq-chevron {
    transform: rotate(180deg);
}

@media (max-width: 640px) {
    .landing-section {
        padding-block: 52px;
    }
}

@media (prefers-reduced-motion: reduce) {
    .faq-chevron {
        transition: none;
    }

    .landing-hero * {
        animation: none;
    }
}
</style>
