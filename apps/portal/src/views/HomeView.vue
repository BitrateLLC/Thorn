<script setup lang="ts">
import { computed, defineAsyncComponent, ref } from 'vue'
import { RouterLink } from 'vue-router'
import AnnouncementBanner from '../components/AnnouncementBanner.vue'
import AnnouncementBell from '../components/AnnouncementBell.vue'
import LinkedText from '../components/LinkedText.vue'
import HeroPreview from '../components/home/HeroPreview.vue'
import HomeIcon from '../components/home/HomeIcon.vue'
import RegionsSection from '../components/home/RegionsSection.vue'
import { type Kind, useShowcase } from '../components/home/useShowcase'
import LocaleMenu from '@thorn/ui/LocaleMenu.vue'
import SiteFooter from '../components/SiteFooter.vue'
import { useAnnouncements } from '../useAnnouncements'
import { useAuth } from '@thorn/shared/useAuth'
import { siteName } from '@thorn/i18n/site'
import { useTheme } from '@thorn/ui/useTheme'
import { locale, localized, useI18n } from '@thorn/i18n'

const { theme, themes, setTheme } = useTheme()
const { user } = useAuth()
const { t, tn } = useI18n()
const notices = useAnnouncements('public')

/** 首屏以下的内容单独加载，不占入口脚本 */
const ProductsSection = defineAsyncComponent(() => import('../components/home/ProductsSection.vue'))
const PricingSection = defineAsyncComponent(() => import('../components/home/PricingSection.vue'))

/** 在售的东西、机房和线路、常见问题都来自后台；没有的区块和导航入口不显示 */
const { store, plans, regions, faqs, ready, mode, sites } = useShowcase()
const priced = computed(() => store.value.products.length > 0 || plans.value.length > 0)
const placed = computed(() => sites.value.length > 0 || regions.value.length > 0)

const badge = computed(() => {
    if (regions.value.length) return tn('home.badge', regions.value.length)
    return sites.value.length ? tn('home.badge.sites', sites.value.length) : ''
})

/** 价格区正在看的是哪一种 */
const kind = ref<Kind>('servers')
function browse(next: Kind) {
    kind.value = next
    document.querySelector('#pricing')?.scrollIntoView({ behavior: 'smooth' })
}

/** 标题逐字入场：中文按字拆，英文按单词拆，避免在单词中间换行 */
const titleLines = computed(() => {
    let order = 0
    return ['title1', 'title2'].map((line) => {
        const text = t(`home.${mode.value}.${line}`)
        return (locale.value === 'en' ? text.split(/(\s+)/) : [...text]).map((text) => ({ text, order: order++ }))
    })
})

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
                        <a href="#products" class="landing-nav-link">{{ t('home.nav.products') }}</a>
                        <a v-if="placed" href="#regions" class="landing-nav-link">{{ t('home.nav.regions') }}</a>
                        <a v-if="priced" href="#pricing" class="landing-nav-link">{{ t('home.nav.pricing') }}</a>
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

            <!-- Hero 内容：左文案 + 右示意卡片。文案跟着卖什么走，读到数据才显示，避免闪一下再变 -->
            <div
                :key="`${ready}-${mode}`"
                class="front-container relative z-10 flex flex-1 flex-col items-center justify-center gap-12 py-10 lg:flex-row lg:items-center lg:justify-between lg:gap-14"
                :class="{ invisible: !ready }">
                <div class="max-w-xl text-center lg:text-left">
                    <span
                        class="hero-badge inline-flex items-center gap-2 rounded-full border border-base-300/80 bg-base-100/70 px-3.5 py-1.5 text-[13px] font-medium text-base-content/70"
                        :class="{ invisible: !badge }">
                        <span class="relative flex h-1.5 w-1.5">
                            <span
                                class="absolute inline-flex h-full w-full animate-ping rounded-full bg-success opacity-70" />
                            <span class="relative inline-flex h-1.5 w-1.5 rounded-full bg-success" />
                        </span>
                        {{ badge }}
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
                        {{ t(`home.${mode}.sub`) }}
                    </p>

                    <div class="mt-8 flex flex-wrap items-center justify-center gap-2.5 lg:justify-start">
                        <RouterLink
                            :to="isLoggedIn ? '/portal' : '/register'"
                            class="hero-cta-item inline-flex h-12 items-center gap-2 rounded-xl bg-primary px-7 text-[15px] font-medium text-primary-content shadow-[0_10px_30px_-12px_rgba(59,130,246,0.7)] transition-transform hover:-translate-y-0.5">
                            <HomeIcon :name="isLoggedIn ? 'user' : 'plus'" :weight="1.8" class="h-4 w-4" />
                            {{ t(isLoggedIn ? 'home.userCenter' : 'home.registerNow') }}
                        </RouterLink>
                        <RouterLink
                            v-if="!isLoggedIn"
                            to="/login"
                            class="hero-cta-item inline-flex h-12 items-center gap-2 rounded-xl border border-base-300 bg-base-100 px-7 text-[15px] font-medium text-base-content/80 transition-colors hover:border-primary/40 hover:text-primary">
                            <HomeIcon name="login" :weight="1.8" class="h-4 w-4" />
                            {{ t('home.loginAccount') }}
                        </RouterLink>
                    </div>

                    <p v-if="mode === 'plans'" class="hero-trust mt-7 text-[13px] text-base-content/50">
                        {{ t('home.trust') }}
                    </p>
                </div>

                <HeroPreview :mode="mode" :store="store" :regions="regions" />
            </div>

            <!-- 向下滚动提示 -->
            <a
                href="#products"
                class="absolute bottom-5 left-1/2 z-10 hidden -translate-x-1/2 lg:flex flex-col items-center gap-1 text-base-content/30 transition-colors hover:text-base-content/60"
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

        <template v-if="ready">
            <ProductsSection :mode="mode" :servers="store.products" :plans="plans" @browse="browse" />
            <RegionsSection v-if="placed" :mode="mode" :sites="sites" :regions="regions" />
            <PricingSection
                v-if="priced"
                v-model:kind="kind"
                :mode="mode"
                :servers="store.products"
                :plans="plans"
                :logged-in="isLoggedIn" />
        </template>

        <!-- FAQ -->
        <section v-if="faqs.length" id="faq" class="landing-section scroll-mt-16">
            <div class="front-container">
                <div v-reveal class="text-center">
                    <p class="landing-eyebrow">{{ t('home.nav.faq') }}</p>
                    <h2 class="landing-title">{{ t('home.faq.title') }}</h2>
                </div>

                <div class="mt-8 flex flex-col gap-2.5">
                    <details
                        v-for="(item, i) in faqs"
                        :key="item.id"
                        v-reveal="Math.min(i, 4) * 70"
                        class="faq-item group rounded-xl border border-base-300 bg-base-100 px-4 py-3.5">
                        <summary
                            class="flex cursor-pointer items-center justify-between gap-3 text-[14.5px] font-medium select-none">
                            {{ localized(item.question, item.question_en) }}
                            <HomeIcon name="chevron" class="faq-chevron h-4 w-4 shrink-0 text-base-content/40" />
                        </summary>
                        <p class="mt-2.5 text-[13.5px] leading-relaxed text-base-content/60">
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
                        {{ t(`home.cta.title.${mode}`) }}
                    </h2>
                    <p class="relative mx-auto mt-3 max-w-xl text-[14px] text-white/80">
                        {{ t(`home.cta.sub.${mode}`) }}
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
.hero-trust {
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

@keyframes enter {
    from {
        opacity: 0;
        transform: var(--from, translateY(16px));
    }
}

/* 各区块是子组件，共用的排版写在这里 */
.brand-tint-bg :deep(.landing-section) {
    padding-block: 72px;
}

.brand-tint-bg :deep(.landing-title) {
    margin-top: 12px;
    font-size: clamp(26px, 3.2vw, 32px);
    line-height: 1.25;
    font-weight: 600;
    letter-spacing: -0.02em;
}

.brand-tint-bg :deep(.landing-eyebrow) {
    font-size: 12.5px;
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

.faq-chevron {
    transition: transform 200ms ease;
}

.faq-item[open] .faq-chevron {
    transform: rotate(180deg);
}

@media (max-width: 640px) {
    .brand-tint-bg :deep(.landing-section) {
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
