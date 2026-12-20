<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { RouterLink } from 'vue-router'
import LocaleMenu from '../components/common/LocaleMenu.vue'
import SiteFooter from '../components/common/SiteFooter.vue'
import RegionFlag from '../components/machines/RegionFlag.vue'
import { useAuth } from '../composables/useAuth'
import { siteName } from '../composables/useSite'
import { useTheme } from '../composables/useTheme'
import { locale, useI18n } from '../i18n'
import gsap from 'gsap'
import { ScrollTrigger } from 'gsap/ScrollTrigger'

gsap.registerPlugin(ScrollTrigger)

const { theme, themes, setTheme } = useTheme()
const { user } = useAuth()
const { t } = useI18n()

/** 悬浮卡片里展示的线路（延迟值会周期性抖动，模拟真实） */
const previewNodes = ref([
    { code: 'HK', proto: 'hysteria2', ping: 24, base: 24, online: true },
    { code: 'JP', proto: 'vless', ping: 38, base: 38, online: true },
    { code: 'SG', proto: 'trojan', ping: 52, base: 52, online: true },
    { code: 'US', proto: 'vless', ping: 128, base: 128, online: true },
    { code: 'DE', proto: 'hysteria2', ping: 186, base: 186, online: false },
    { code: 'KR', proto: 'shadowsocks', ping: 44, base: 44, online: true },
])

const regions = ['HK', 'JP', 'SG', 'KR', 'TW', 'US', 'CA', 'DE', 'NL', 'GB', 'FR', 'AU']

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

const plans = [
    { key: 'starter', price: '¥15', days: 30, traffic: '100 GB', lines: 3, devices: 3 },
    { key: 'pro', price: '¥35', days: 30, traffic: '500 GB', lines: 6, devices: 5, hot: true },
    { key: 'max', price: '¥68', days: 90, traffic: '2 TB', lines: 9, devices: 10 },
]

const faqs = ['share', 'clients', 'quota', 'leak']

const rootEl = ref<HTMLElement | null>(null)

let gsapCtx: gsap.Context | null = null
let pingTimer: number | undefined

/** 把标题拆成 span 做逐字入场；英文按单词拆，避免在单词中间换行 */
function splitTitleChars(): HTMLElement[] {
    const title = document.querySelector('.hero-title')
    if (!title) return []
    const splitText = (node: Text, parent: Element) => {
        const frag = document.createDocumentFragment()
        const text = node.textContent ?? ''
        for (const ch of locale.value === 'en' ? text.split(/(\s+)/) : text) {
            if (ch.trim() === '') {
                frag.append(document.createTextNode(ch))
                continue
            }
            const span = document.createElement('span')
            span.className = 'hero-char'
            span.textContent = ch
            frag.append(span)
        }
        parent.replaceChild(frag, node)
    }
    ;[...title.childNodes].forEach((n) => {
        if (n.nodeType === Node.TEXT_NODE) splitText(n as Text, title)
    })
    const accent = title.querySelector('.hero-accent')
    if (accent) {
        ;[...accent.childNodes].forEach((n) => {
            if (n.nodeType === Node.TEXT_NODE) splitText(n as Text, accent)
        })
    }
    return gsap.utils.toArray<HTMLElement>('.hero-char')
}

function setupHeroAnimation() {
    const chars = splitTitleChars()
    const tl = gsap.timeline({ defaults: { ease: 'power3.out' } })
    // 统一用 fromTo 显式声明起止值：终点不依赖运行时捕获，避免入场终点被污染卡在透明起点
    tl.fromTo('.hero-badge', { y: 14, opacity: 0 }, { y: 0, opacity: 1, duration: 0.5 })
        .fromTo(
            chars,
            { y: 24, opacity: 0, rotate: 6 },
            { y: 0, opacity: 1, rotate: 0, duration: 0.7, stagger: 0.032 },
            '-=0.25',
        )
        .fromTo('.hero-sub', { y: 18, opacity: 0 }, { y: 0, opacity: 1, duration: 0.6 }, '-=0.55')
        .fromTo('.hero-cta-item', { y: 16, opacity: 0 }, { y: 0, opacity: 1, duration: 0.55, stagger: 0.1 }, '-=0.4')
        .fromTo('.hero-trust', { opacity: 0 }, { opacity: 1, duration: 0.5 }, '-=0.3')
        .fromTo(
            '.preview-card',
            { y: 32, opacity: 0, scale: 0.96, rotate: 1.5 },
            { y: 0, opacity: 1, scale: 1, rotate: 0, duration: 0.9 },
            '-=0.55',
        )
        .fromTo('.preview-row', { x: 22, opacity: 0 }, { x: 0, opacity: 1, duration: 0.5, stagger: 0.06 }, '-=0.4')

    // 卡片轻微悬浮 + 延迟数字周期跳动
    gsap.to('.preview-wrap', { y: 9, duration: 4, repeat: -1, yoyo: true, ease: 'sine.inOut' })

    // 滚动时：Hero 内容轻微上移淡出，卡片反向视差
    gsap.to('.landing-hero-body', {
        yPercent: -7,
        opacity: 0.35,
        ease: 'none',
        scrollTrigger: { trigger: '.landing-hero', start: 'top top', end: 'bottom top', scrub: true },
    })
    gsap.to('.preview-wrap', {
        yPercent: 14,
        ease: 'none',
        scrollTrigger: { trigger: '.landing-hero', start: 'top top', end: 'bottom top', scrub: true },
    })

    // 区块进入视口
    const enter = (trigger: Element, start: string) => ({
        trigger,
        start,
        toggleActions: 'play none none none',
    })

    gsap.utils.toArray<HTMLElement>('[data-anim="up"]').forEach((el) => {
        gsap.fromTo(
            el,
            { y: 42, opacity: 0 },
            { y: 0, opacity: 1, duration: 1, ease: 'power3.out', scrollTrigger: enter(el, 'top 94%') },
        )
    })

    gsap.utils.toArray<HTMLElement>('[data-anim="group"]').forEach((group) => {
        const items = group.querySelectorAll('[data-anim-item]')
        gsap.fromTo(
            items,
            { y: 36, opacity: 0, scale: 0.97 },
            {
                y: 0,
                opacity: 1,
                scale: 1,
                duration: 0.85,
                stagger: 0.1,
                ease: 'power3.out',
                scrollTrigger: enter(group, 'top 92%'),
            },
        )
    })

    gsap.utils.toArray<HTMLElement>('[data-anim="scale"]').forEach((el) => {
        gsap.fromTo(
            el,
            { y: 30, scale: 0.96, opacity: 0 },
            { y: 0, scale: 1, opacity: 1, duration: 1, ease: 'power3.out', scrollTrigger: enter(el, 'top 90%') },
        )
    })

    // 地区滚动带
    const track = document.querySelector('.marquee-track')
    if (track) {
        gsap.to(track, { xPercent: -50, duration: 34, ease: 'none', repeat: -1 })
    }
}

onMounted(() => {
    gsapCtx = gsap.context(() => {
        setupHeroAnimation()
    }, rootEl.value ?? undefined)
    pingTimer = window.setInterval(() => {
        previewNodes.value.forEach((n) => {
            n.ping = Math.max(12, Math.round(n.base + (Math.random() * 10 - 5)))
        })
    }, 2400)
})

onBeforeUnmount(() => {
    if (pingTimer !== undefined) window.clearInterval(pingTimer)
    gsapCtx?.revert()
    gsapCtx = null
})

function toggleTheme() {
    const other = themes.find((t) => t !== theme.value) ?? 'thorn'
    setTheme(other)
}

const isLoggedIn = computed(() => Boolean(user.value))
</script>

<template>
    <div ref="rootEl" class="brand-tint-bg relative flex min-h-screen flex-col">
        <!-- Hero -->
        <section class="landing-hero relative flex min-h-[100svh] flex-col overflow-hidden">
            <div class="hero-grid pointer-events-none absolute inset-0" aria-hidden="true" />

            <!-- 导航 -->
            <header class="relative z-20">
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
                        <a href="#regions" class="landing-nav-link">{{ t('home.nav.regions') }}</a>
                        <a href="#pricing" class="landing-nav-link">{{ t('home.nav.pricing') }}</a>
                        <a href="#faq" class="landing-nav-link">{{ t('home.nav.faq') }}</a>
                    </nav>

                    <div class="ml-auto flex items-center gap-2">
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
                            <RouterLink
                                to="/login?mode=register"
                                class="inline-flex h-10 items-center gap-1.5 rounded-xl bg-primary px-3.5 text-[14.5px] whitespace-nowrap sm:px-5 font-medium text-primary-content shadow-[0_10px_30px_-14px_rgba(59,130,246,0.8)] transition-opacity hover:opacity-90">
                                {{ t('home.register') }}
                                <svg
                                    viewBox="0 0 24 24"
                                    class="hidden h-3.5 w-3.5 sm:block"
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
                class="landing-hero-body front-container relative z-10 flex flex-1 flex-col items-center justify-center gap-12 py-10 lg:flex-row lg:items-center lg:justify-between lg:gap-14">
                <div class="max-w-xl text-center lg:text-left">
                    <span
                        class="hero-badge inline-flex items-center gap-2 rounded-full border border-base-300/80 bg-base-100/70 px-3.5 py-1.5 text-[12.5px] font-medium text-base-content/70 backdrop-blur">
                        <span class="relative flex h-1.5 w-1.5">
                            <span
                                class="absolute inline-flex h-full w-full animate-ping rounded-full bg-success opacity-70" />
                            <span class="relative inline-flex h-1.5 w-1.5 rounded-full bg-success" />
                        </span>
                        {{ t('home.badge') }}
                    </span>

                    <h1
                        :key="locale"
                        class="hero-title mt-6 text-[38px] leading-[1.12] font-semibold tracking-tight sm:text-[52px] lg:text-[56px]">
                        {{ t('home.title1') }}
                        <br />
                        <span class="hero-accent text-primary">{{ t('home.title2') }}</span>
                    </h1>

                    <p class="hero-sub mt-5 text-[15px] leading-relaxed text-base-content/65 sm:text-[16.5px]">
                        {{ t('home.sub') }}
                    </p>

                    <div class="hero-cta mt-8 flex flex-wrap items-center justify-center gap-2.5 lg:justify-start">
                        <RouterLink
                            :to="isLoggedIn ? '/portal' : '/login?mode=register'"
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
                        class="preview-card rounded-2xl border border-base-300 bg-base-100/90 p-5 shadow-[0_24px_60px_-36px_rgba(15,23,42,0.35)] backdrop-blur">
                        <div class="flex items-center justify-between">
                            <div class="flex items-center gap-2">
                                <span class="h-1.5 w-1.5 rounded-full bg-success" />
                                <span class="text-[12.5px] font-medium">{{ t('home.card.status') }}</span>
                            </div>
                            <span class="rounded bg-primary/10 px-2 py-0.5 text-[10.5px] font-medium text-primary">
                                {{ t('home.plan.pro') }}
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

                        <div class="mt-3.5 flex flex-col gap-1.5">
                            <div
                                v-for="n in previewNodes"
                                :key="n.code"
                                class="preview-row flex items-center gap-2.5 rounded-lg border border-base-300/70 bg-base-100 px-3 py-2">
                                <RegionFlag :code="n.code" />
                                <div class="min-w-0 flex-1">
                                    <div class="truncate text-[12px] font-medium">{{ t(`home.city.${n.code}`) }}</div>
                                    <div class="text-[10.5px] tracking-wide text-base-content/45 uppercase">
                                        {{ n.proto }}
                                    </div>
                                </div>
                                <span
                                    class="num text-[11px] font-medium"
                                    :class="n.online ? 'text-success' : 'text-error'">
                                    {{ n.ping }} ms
                                </span>
                                <span class="h-1.5 w-1.5 rounded-full" :class="n.online ? 'bg-success' : 'bg-error'" />
                            </div>
                        </div>

                        <div class="mt-3.5 flex items-center justify-between text-[11px] text-base-content/50">
                            <span>{{ t('home.card.summary') }}</span>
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
                <div data-anim="up" class="max-w-2xl">
                    <p class="landing-eyebrow">{{ t('home.features.eyebrow') }}</p>
                    <h2 class="mt-3 text-[26px] leading-tight font-semibold tracking-tight sm:text-[32px]">
                        {{ t('home.features.title') }}
                    </h2>
                    <p class="mt-2.5 text-[13.5px] leading-relaxed text-base-content/55">
                        {{ t('home.features.sub') }}
                    </p>
                </div>

                <div data-anim="group" class="mt-9 grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
                    <div
                        v-for="f in features"
                        :key="f.key"
                        data-anim-item
                        class="group rounded-2xl border border-base-300 bg-base-100 p-5 transition-all hover:-translate-y-1 hover:border-primary/30 hover:shadow-[0_20px_50px_-32px_rgba(0,0,0,0.4)]">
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
        <section id="regions" class="landing-section scroll-mt-16 py-0!">
            <div class="front-container py-10">
                <div data-anim="up" class="flex flex-wrap items-end justify-between gap-3">
                    <div>
                        <p class="landing-eyebrow">{{ t('home.regions.eyebrow') }}</p>
                        <h2 class="mt-2 text-[22px] font-semibold tracking-tight sm:text-[26px]">
                            {{ t('home.regions.title') }}
                        </h2>
                    </div>
                    <p class="text-[12px] text-base-content/45">
                        {{ t('home.regions.sub') }}
                    </p>
                </div>
            </div>

            <div class="front-container pb-10">
                <div class="marquee-mask relative overflow-hidden">
                    <div class="marquee-track flex w-max items-center gap-3">
                        <template v-for="round in 2" :key="round">
                            <div
                                v-for="r in regions"
                                :key="`${round}-${r}`"
                                class="flex shrink-0 items-center gap-2 rounded-full border border-base-300 bg-base-100 px-3.5 py-2">
                                <RegionFlag :code="r" />
                                <span class="text-[12.5px] text-base-content/75">{{ t(`home.region.${r}`) }}</span>
                            </div>
                        </template>
                    </div>
                </div>
            </div>
        </section>

        <!-- 套餐 -->
        <section id="pricing" class="landing-section scroll-mt-16">
            <div class="front-container">
                <div data-anim="up" class="text-center">
                    <p class="landing-eyebrow">{{ t('home.pricing.eyebrow') }}</p>
                    <h2 class="mt-3 text-[26px] leading-tight font-semibold tracking-tight sm:text-[32px]">
                        {{ t('home.pricing.title') }}
                    </h2>
                    <p class="mt-2.5 text-[13.5px] text-base-content/55">{{ t('home.pricing.sub') }}</p>
                </div>

                <div data-anim="group" class="mt-9 grid grid-cols-1 gap-4 md:grid-cols-3">
                    <div
                        v-for="plan in plans"
                        :key="plan.key"
                        data-anim-item
                        class="relative flex flex-col rounded-2xl border p-6 transition-all hover:-translate-y-1"
                        :class="
                            plan.hot
                                ? 'border-primary/40 bg-[color-mix(in_oklab,var(--color-primary)_5%,var(--color-base-100))] shadow-[0_24px_60px_-40px_rgba(59,130,246,0.55)]'
                                : 'border-base-300 bg-base-100'
                        ">
                        <span
                            v-if="plan.hot"
                            class="absolute -top-2.5 left-6 rounded-full bg-primary px-2.5 py-0.5 text-[10.5px] font-medium text-primary-content">
                            {{ t('home.pricing.hot') }}
                        </span>
                        <div class="flex items-baseline justify-between">
                            <h3 class="text-[15px] font-semibold">{{ t(`home.plan.${plan.key}`) }}</h3>
                            <span class="text-[11.5px] text-base-content/45">
                                {{ t('home.plan.days', { n: plan.days }) }}
                            </span>
                        </div>
                        <p class="mt-1 text-[12px] text-base-content/50">{{ t(`home.plan.${plan.key}.desc`) }}</p>
                        <div class="mt-5 flex items-baseline gap-1">
                            <span class="text-[32px] leading-none font-semibold tracking-tight">{{ plan.price }}</span>
                            <span class="text-[12px] text-base-content/45">{{ t('home.pricing.per') }}</span>
                        </div>
                        <ul class="mt-5 flex flex-col gap-2 text-[12.5px] text-base-content/65">
                            <li class="flex items-center gap-2">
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
                                {{ t('home.plan.traffic', { n: plan.traffic }) }}
                            </li>
                            <li class="flex items-center gap-2">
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
                                {{ t('home.plan.lines', { n: plan.lines }) }}
                            </li>
                            <li class="flex items-center gap-2">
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
                                {{ t('home.plan.devices', { n: plan.devices }) }}
                            </li>
                        </ul>
                        <RouterLink
                            to="/login?mode=register"
                            class="mt-6 inline-flex h-10 items-center justify-center rounded-xl text-[13px] font-medium transition-colors"
                            :class="
                                plan.hot
                                    ? 'bg-primary text-primary-content hover:opacity-90'
                                    : 'border border-base-300 text-base-content/75 hover:border-primary/40 hover:text-primary'
                            ">
                            {{ t('home.pricing.start') }}
                        </RouterLink>
                    </div>
                </div>
            </div>
        </section>

        <!-- FAQ -->
        <section id="faq" class="landing-section scroll-mt-16">
            <div class="front-container">
                <div data-anim="up" class="text-center">
                    <p class="landing-eyebrow">{{ t('home.nav.faq') }}</p>
                    <h2 class="mt-3 text-[26px] font-semibold tracking-tight sm:text-[30px]">
                        {{ t('home.faq.title') }}
                    </h2>
                </div>

                <div data-anim="group" class="mt-8 flex flex-col gap-2.5">
                    <details
                        v-for="item in faqs"
                        :key="item"
                        data-anim-item
                        class="faq-item group rounded-xl border border-base-300 bg-base-100 px-4 py-3.5">
                        <summary
                            class="flex cursor-pointer items-center justify-between gap-3 text-[13.5px] font-medium select-none">
                            {{ t(`home.faq.${item}`) }}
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
                            {{ t(`home.faq.${item}.a`) }}
                        </p>
                    </details>
                </div>
            </div>
        </section>

        <!-- 底部 CTA -->
        <section class="landing-section">
            <div class="front-container">
                <div
                    data-anim="scale"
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
                            :to="isLoggedIn ? '/portal' : '/login?mode=register'"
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

.hero-char {
    display: inline-block;
    will-change: transform, opacity;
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
}
</style>
