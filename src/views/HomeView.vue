<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { RouterLink } from 'vue-router'
import RegionFlag from '../components/machines/RegionFlag.vue'
import { useAuth } from '../composables/useAuth'
import { useTheme } from '../composables/useTheme'
import gsap from 'gsap'
import { ScrollTrigger } from 'gsap/ScrollTrigger'

gsap.registerPlugin(ScrollTrigger)

const { theme, themes, setTheme } = useTheme()
const { user, canAccessAdmin, hasAdminSession } = useAuth()

/** 悬浮卡片里展示的线路（延迟值会周期性抖动，模拟真实） */
const previewNodes = ref([
    { code: 'HK', city: '香港 HK-01', proto: 'hysteria2', ping: 24, base: 24, online: true },
    { code: 'JP', city: '东京 JP-01', proto: 'vless', ping: 38, base: 38, online: true },
    { code: 'SG', city: '新加坡 SG-01', proto: 'trojan', ping: 52, base: 52, online: true },
    { code: 'US', city: '洛杉矶 US-01', proto: 'vless', ping: 128, base: 128, online: true },
    { code: 'DE', city: '法兰克福 DE-01', proto: 'hysteria2', ping: 186, base: 186, online: false },
    { code: 'KR', city: '首尔 KR-01', proto: 'shadowsocks', ping: 44, base: 44, online: true },
])

const regions = [
    { code: 'HK', name: '香港' },
    { code: 'JP', name: '日本' },
    { code: 'SG', name: '新加坡' },
    { code: 'KR', name: '韩国' },
    { code: 'TW', name: '中国台湾' },
    { code: 'US', name: '美国' },
    { code: 'CA', name: '加拿大' },
    { code: 'DE', name: '德国' },
    { code: 'NL', name: '荷兰' },
    { code: 'GB', name: '英国' },
    { code: 'FR', name: '法国' },
    { code: 'AU', name: '澳大利亚' },
]

const features = [
    {
        title: '全球优质线路',
        desc: '香港、日本、新加坡、美国等 10+ 地区，BGP 优化入口 + 原生 IP 出口，晚高峰也能跑满带宽。',
        icon: [
            'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18Z',
            'M3 12h18',
            'M12 3c2.4 2.6 3.8 5.7 3.8 9S14.4 18.4 12 21c-2.4-2.6-3.8-5.7-3.8-9S9.6 5.6 12 3Z',
        ],
    },
    {
        title: '链式 Relay 中转',
        desc: '多跳串联入口与出口，绕开拥塞链路；订阅里自动下发 dialer-proxy / underlying-proxy 配置。',
        icon: ['M5 6.5h6a3.5 3.5 0 0 1 0 7H9a3.5 3.5 0 0 0 0 7h10', 'M17 17.5l-3-3 3-3'],
    },
    {
        title: '多客户端一键导入',
        desc: '同一链接按 UA 自动适配 Clash Meta、sing-box、Surge、Shadowrocket，也可复制各客户端专属格式。',
        icon: ['M4.5 8.5 12 4l7.5 4.5v7L12 20l-7.5-4.5z', 'M12 12v8', 'M4.5 8.5 12 12l7.5-3.5'],
    },
    {
        title: '用量透明可控',
        desc: '流量、设备数、到期时间实时可见；支持自助重置订阅链接与节点密钥，失效链接立即作废。',
        icon: ['M12 3.5 4.5 7v5c0 4.3 3 7.4 7.5 8.5 4.5-1.1 7.5-4.2 7.5-8.5V7z', 'm9 12 2.2 2.2L15.5 10'],
    },
]

const plans = [
    {
        name: '入门版',
        price: '¥15',
        cycle: '30 天',
        desc: '个人轻量使用',
        traffic: '100 GB',
        lines: '3 条线路',
        devices: '3 台设备',
    },
    {
        name: '专业版',
        price: '¥35',
        cycle: '30 天',
        desc: '性价比之选，支持链式中转',
        traffic: '500 GB',
        lines: '6 条线路',
        devices: '5 台设备',
        hot: true,
    },
    {
        name: '旗舰版',
        price: '¥68',
        cycle: '90 天',
        desc: '大流量、多设备重度使用',
        traffic: '2 TB',
        lines: '9 条线路',
        devices: '10 台设备',
    },
]

const faqs = [
    {
        q: '订阅链接可以多人共用吗？',
        a: '不建议。订阅链接绑定账号与流量配额，多人共用会触发设备数限制并可能导致链接被停用。',
    },
    {
        q: '支持哪些客户端？',
        a: 'Clash Meta / Mihomo、sing-box、Surge、Shadowrocket 等主流客户端均可直接导入；同一链接会根据客户端 UA 自动返回对应格式。',
    },
    { q: '流量用完了怎么办？', a: '可以在用户中心升级或续费套餐，开通后配额立即恢复，订阅链接保持不变。' },
    {
        q: '链接泄露了怎么处理？',
        a: '在用户中心点「重置链接」立即作废旧链接；若担心节点密钥泄露，可选择「重置链接与密钥」一并更换。',
    },
]

const rootEl = ref<HTMLElement | null>(null)

let gsapCtx: gsap.Context | null = null
let pingTimer: number | undefined

/** 把标题按字符拆成 span，方便做逐字入场 */
function splitTitleChars(): HTMLElement[] {
    const title = document.querySelector('.hero-title')
    if (!title) return []
    const splitText = (node: Text, parent: Element) => {
        const frag = document.createDocumentFragment()
        for (const ch of node.textContent ?? '') {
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
    const gradient = title.querySelector('.hero-gradient-text')
    if (gradient) {
        ;[...gradient.childNodes].forEach((n) => {
            if (n.nodeType === Node.TEXT_NODE) splitText(n as Text, gradient)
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

    // 背景光斑缓慢漂移
    gsap.to('.hero-blob-a', { x: 46, y: 30, scale: 1.12, duration: 14, repeat: -1, yoyo: true, ease: 'sine.inOut' })
    gsap.to('.hero-blob-b', { x: -54, y: -34, scale: 1.08, duration: 18, repeat: -1, yoyo: true, ease: 'sine.inOut' })
    gsap.to('.hero-blob-c', {
        x: 40,
        y: -26,
        scale: 1.14,
        duration: 16,
        repeat: -1,
        yoyo: true,
        ease: 'sine.inOut',
        delay: -6,
    })

    // 滚动时：Hero 内容轻微上移淡出，卡片反向视差
    gsap.to('.hero-content', {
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

const consolePath = computed(() => {
    if (!isLoggedIn.value) return '/login'
    if (hasAdminSession.value && canAccessAdmin.value) return '/admin/dashboard'
    return '/portal'
})
</script>

<template>
    <div ref="rootEl" class="flex min-h-screen flex-col">
        <!-- Hero -->
        <section class="landing-hero relative flex min-h-[100svh] flex-col overflow-hidden">
            <!-- 背景：网格 + 光晕 -->
            <div class="hero-grid pointer-events-none absolute inset-0" />
            <div class="hero-blob hero-blob-a" />
            <div class="hero-blob hero-blob-b" />
            <div class="hero-blob hero-blob-c" />

            <!-- 导航 -->
            <header class="relative z-20">
                <div class="landing-container relative flex h-[72px] items-center px-5 sm:px-8">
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
                        <span class="text-[20px] font-bold tracking-tight">Thorn</span>
                    </RouterLink>

                    <nav class="absolute left-1/2 hidden -translate-x-1/2 items-center gap-1.5 md:flex">
                        <a href="#features" class="landing-nav-link">功能</a>
                        <a href="#regions" class="landing-nav-link">线路</a>
                        <a href="#pricing" class="landing-nav-link">套餐</a>
                        <a href="#faq" class="landing-nav-link">常见问题</a>
                    </nav>

                    <div class="ml-auto flex items-center gap-2">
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
                        <template v-if="isLoggedIn">
                            <RouterLink
                                :to="consolePath"
                                class="inline-flex h-10 items-center rounded-xl bg-primary px-5 text-[14.5px] font-medium text-primary-content shadow-[0_10px_30px_-14px_rgba(59,130,246,0.8)] transition-opacity hover:opacity-90">
                                {{ hasAdminSession ? '进入后台' : '进入用户中心' }}
                            </RouterLink>
                        </template>
                        <template v-else>
                            <RouterLink
                                to="/login"
                                class="hidden h-10 items-center rounded-xl px-4 text-[14.5px] font-medium text-base-content/75 transition-colors hover:bg-base-content/[0.06] hover:text-base-content sm:inline-flex">
                                登录
                            </RouterLink>
                            <RouterLink
                                to="/login?mode=register"
                                class="inline-flex h-10 items-center gap-1.5 rounded-xl bg-primary px-5 text-[14.5px] font-medium text-primary-content shadow-[0_10px_30px_-14px_rgba(59,130,246,0.8)] transition-opacity hover:opacity-90">
                                免费注册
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
                class="hero-content landing-container relative z-10 flex flex-1 flex-col items-center justify-center gap-12 py-10 lg:flex-row lg:items-center lg:justify-between lg:gap-14">
                <div class="max-w-xl text-center lg:text-left">
                    <span
                        class="hero-badge inline-flex items-center gap-2 rounded-full border border-base-300/80 bg-base-100/70 px-3.5 py-1.5 text-[12.5px] font-medium text-base-content/70 backdrop-blur">
                        <span class="relative flex h-1.5 w-1.5">
                            <span
                                class="absolute inline-flex h-full w-full animate-ping rounded-full bg-success opacity-70" />
                            <span class="relative inline-flex h-1.5 w-1.5 rounded-full bg-success" />
                        </span>
                        全球 10+ 地区 · 线路实时在线
                    </span>

                    <h1
                        class="hero-title mt-6 text-[38px] leading-[1.12] font-semibold tracking-tight sm:text-[52px] lg:text-[56px]">
                        稳定访问全球
                        <br />
                        <span class="hero-gradient-text">内容与服务</span>
                    </h1>

                    <p class="hero-sub mt-5 text-[15px] leading-relaxed text-base-content/65 sm:text-[16.5px]">
                        Thorn 为 YouTube、Instagram、Reddit、GitHub 等常用平台优化连接路径，
                        让跨区域浏览、办公与娱乐更快、更稳。
                    </p>

                    <div class="hero-cta mt-8 flex flex-wrap items-center justify-center gap-2.5 lg:justify-start">
                        <RouterLink
                            :to="isLoggedIn ? consolePath : '/login?mode=register'"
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
                                <path d="M12 4.5v15M4.5 12h15" />
                            </svg>
                            {{ isLoggedIn ? '进入用户中心' : '立即注册' }}
                        </RouterLink>
                        <RouterLink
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
                            登录账号
                        </RouterLink>
                    </div>

                    <p class="hero-trust mt-7 text-[12.5px] text-base-content/45">
                        支持 Clash Meta · sing-box · Surge · Shadowrocket · Stash
                    </p>
                </div>

                <!-- 产品预览卡 -->
                <div class="preview-wrap w-full max-w-[440px]">
                    <div
                        class="preview-card rounded-2xl border border-base-300 bg-base-100/90 p-5 shadow-[0_40px_90px_-50px_rgba(30,64,175,0.55)] backdrop-blur">
                        <div class="flex items-center justify-between">
                            <div class="flex items-center gap-2">
                                <span class="h-1.5 w-1.5 rounded-full bg-success" />
                                <span class="text-[12.5px] font-medium">订阅正常运行</span>
                            </div>
                            <span class="rounded bg-primary/10 px-2 py-0.5 text-[10.5px] font-medium text-primary">
                                专业版
                            </span>
                        </div>

                        <div class="mt-3.5 rounded-lg bg-base-200/60 px-3 py-2.5">
                            <div class="flex items-center justify-between text-[11px] text-base-content/55">
                                <span>本月流量</span>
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
                                    <div class="truncate text-[12px] font-medium">{{ n.city }}</div>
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
                            <span>6 条线路 · 4 个客户端</span>
                            <span class="inline-flex items-center gap-1 font-medium text-primary">
                                复制订阅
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
                aria-label="向下滚动查看功能">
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
            <div class="landing-container px-5 sm:px-8">
                <div data-anim="up" class="max-w-2xl">
                    <p class="landing-eyebrow">为什么选择 Thorn</p>
                    <h2 class="mt-3 text-[26px] leading-tight font-semibold tracking-tight sm:text-[32px]">
                        为稳定而设计的订阅服务
                    </h2>
                    <p class="mt-2.5 text-[13.5px] leading-relaxed text-base-content/55">
                        从线路、协议到下发链路都做过优化，不需要额外折腾规则，导入就能用。
                    </p>
                </div>

                <div data-anim="group" class="mt-9 grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
                    <div
                        v-for="f in features"
                        :key="f.title"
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
                        <h3 class="mt-4 text-[14.5px] font-semibold">{{ f.title }}</h3>
                        <p class="mt-2 text-[12.5px] leading-relaxed text-base-content/55">{{ f.desc }}</p>
                    </div>
                </div>
            </div>
        </section>

        <!-- 地区滚动带 -->
        <section id="regions" class="landing-section scroll-mt-16 border-y border-base-300/70 bg-base-200 py-0!">
            <div class="landing-container px-5 py-10 sm:px-8">
                <div data-anim="up" class="flex flex-wrap items-end justify-between gap-3">
                    <div>
                        <p class="landing-eyebrow">线路覆盖</p>
                        <h2 class="mt-2 text-[22px] font-semibold tracking-tight sm:text-[26px]">
                            12 个地区，随时切换
                        </h2>
                    </div>
                    <p class="text-[12px] text-base-content/45">
                        入口就近接入，出口原生 IP；支持链式 Relay 组合更多路径
                    </p>
                </div>
            </div>

            <div class="landing-container px-5 pb-10 sm:px-8">
                <div class="marquee-mask relative overflow-hidden">
                    <div class="marquee-track flex w-max items-center gap-3">
                        <template v-for="round in 2" :key="round">
                            <div
                                v-for="r in regions"
                                :key="`${round}-${r.code}`"
                                class="flex shrink-0 items-center gap-2 rounded-full border border-base-300 bg-base-100 px-3.5 py-2">
                                <RegionFlag :code="r.code" />
                                <span class="text-[12.5px] text-base-content/75">{{ r.name }}</span>
                            </div>
                        </template>
                    </div>
                </div>
            </div>
        </section>

        <!-- 套餐 -->
        <section id="pricing" class="landing-section scroll-mt-16">
            <div class="landing-container px-5 sm:px-8">
                <div data-anim="up" class="text-center">
                    <p class="landing-eyebrow">价格</p>
                    <h2 class="mt-3 text-[26px] leading-tight font-semibold tracking-tight sm:text-[32px]">
                        简单透明的套餐
                    </h2>
                    <p class="mt-2.5 text-[13.5px] text-base-content/55">不限制单节点速度，只按流量与时长计费</p>
                </div>

                <div data-anim="group" class="mt-9 grid grid-cols-1 gap-4 md:grid-cols-3">
                    <div
                        v-for="plan in plans"
                        :key="plan.name"
                        data-anim-item
                        class="relative flex flex-col rounded-2xl border p-6 transition-all hover:-translate-y-1"
                        :class="
                            plan.hot
                                ? 'border-primary/40 bg-primary/[0.04] shadow-[0_24px_60px_-40px_rgba(59,130,246,0.55)]'
                                : 'border-base-300 bg-base-100'
                        ">
                        <span
                            v-if="plan.hot"
                            class="absolute -top-2.5 left-6 rounded-full bg-primary px-2.5 py-0.5 text-[10.5px] font-medium text-primary-content">
                            最受欢迎
                        </span>
                        <div class="flex items-baseline justify-between">
                            <h3 class="text-[15px] font-semibold">{{ plan.name }}</h3>
                            <span class="text-[11.5px] text-base-content/45">{{ plan.cycle }}</span>
                        </div>
                        <p class="mt-1 text-[12px] text-base-content/50">{{ plan.desc }}</p>
                        <div class="mt-5 flex items-baseline gap-1">
                            <span class="text-[32px] leading-none font-semibold tracking-tight">{{ plan.price }}</span>
                            <span class="text-[12px] text-base-content/45">/ 期</span>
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
                                {{ plan.traffic }} 流量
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
                                {{ plan.lines }}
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
                                同时 {{ plan.devices }}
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
                            开始使用
                        </RouterLink>
                    </div>
                </div>
            </div>
        </section>

        <!-- FAQ -->
        <section id="faq" class="landing-section scroll-mt-16 border-t border-base-300/70">
            <div class="landing-container px-5 sm:px-8">
                <div data-anim="up" class="text-center">
                    <p class="landing-eyebrow">常见问题</p>
                    <h2 class="mt-3 text-[26px] font-semibold tracking-tight sm:text-[30px]">使用前你可能想知道</h2>
                </div>

                <div data-anim="group" class="mt-8 flex flex-col gap-2.5">
                    <details
                        v-for="item in faqs"
                        :key="item.q"
                        data-anim-item
                        class="faq-item group rounded-xl border border-base-300 bg-base-100 px-4 py-3.5">
                        <summary
                            class="flex cursor-pointer items-center justify-between gap-3 text-[13.5px] font-medium select-none">
                            {{ item.q }}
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
                        <p class="mt-2.5 text-[12.5px] leading-relaxed text-base-content/55">{{ item.a }}</p>
                    </details>
                </div>
            </div>
        </section>

        <!-- 底部 CTA -->
        <section class="landing-section">
            <div class="landing-container px-5 sm:px-8">
                <div
                    data-anim="scale"
                    class="relative overflow-hidden rounded-3xl px-6 py-12 text-center text-white sm:px-10 sm:py-16"
                    style="background-image: linear-gradient(135deg, #3b82f6 0%, #2563eb 52%, #1d4ed8 100%)">
                    <div
                        class="pointer-events-none absolute -top-24 -right-10 h-64 w-64 rounded-full border border-white/15" />
                    <div
                        class="pointer-events-none absolute -bottom-28 -left-10 h-72 w-72 rounded-full border border-white/10" />
                    <h2 class="relative text-[26px] leading-tight font-semibold tracking-tight sm:text-[32px]">
                        现在开始，三十秒接入
                    </h2>
                    <p class="relative mx-auto mt-3 max-w-xl text-[13.5px] text-white/75">
                        注册后选择套餐，复制订阅链接导入客户端即可使用；随时在用户中心查看流量与到期时间。
                    </p>
                    <div class="relative mt-7 flex flex-wrap items-center justify-center gap-2.5">
                        <RouterLink
                            :to="isLoggedIn ? consolePath : '/login?mode=register'"
                            class="inline-flex h-11 items-center rounded-xl bg-white px-6 text-[14px] font-medium text-[#1d4ed8] transition-transform hover:-translate-y-0.5">
                            {{ isLoggedIn ? '进入用户中心' : '免费注册' }}
                        </RouterLink>
                        <RouterLink
                            to="/login"
                            class="inline-flex h-11 items-center rounded-xl bg-white/12 px-6 text-[14px] font-medium text-white ring-1 ring-white/25 ring-inset transition-colors hover:bg-white/20">
                            登录账号
                        </RouterLink>
                    </div>
                </div>
            </div>
        </section>

        <!-- 页脚 -->
        <footer class="relative border-t border-base-300/70 py-7">
            <div
                class="landing-container relative flex items-center justify-center px-5 text-[11.5px] text-base-content/40 sm:px-8">
                <span class="absolute left-5 hidden sm:block sm:left-8">All rights reserved</span>
                <span>© {{ new Date().getFullYear() }} Thorn · Rose Agent 订阅服务</span>
            </div>
        </footer>
    </div>
</template>

<style scoped>
.landing-hero {
    background-color: color-mix(in oklab, var(--color-primary) 6%, var(--color-base-200));
}

.hero-grid {
    background-image:
        linear-gradient(to right, color-mix(in oklab, var(--color-base-content) 10%, transparent) 1px, transparent 1px),
        linear-gradient(to bottom, color-mix(in oklab, var(--color-base-content) 10%, transparent) 1px, transparent 1px);
    background-size: 56px 56px;
    mask-image: radial-gradient(ellipse 70% 60% at 50% 42%, #000 35%, transparent 78%);
    -webkit-mask-image: radial-gradient(ellipse 70% 60% at 50% 42%, #000 35%, transparent 78%);
}

.hero-blob {
    position: absolute;
    border-radius: 9999px;
    filter: blur(64px);
    pointer-events: none;
    opacity: 0.8;
}

.hero-blob-a {
    top: -14%;
    left: 6%;
    width: 520px;
    height: 520px;
    background: color-mix(in oklab, var(--color-primary) 32%, transparent);
}

.hero-blob-b {
    right: 2%;
    bottom: -20%;
    width: 580px;
    height: 580px;
    background: color-mix(in oklab, #a855f7 24%, transparent);
}

.hero-blob-c {
    left: -12%;
    bottom: -14%;
    width: 440px;
    height: 440px;
    background: color-mix(in oklab, #0ea5e9 20%, transparent);
}

.hero-gradient-text {
    background-image: linear-gradient(100deg, #2563eb, #7c3aed 55%, #0ea5e9);
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
}

.hero-char {
    display: inline-block;
    will-change: transform, opacity;
}

.landing-container {
    margin-inline: auto;
    width: 100%;
    max-width: 1720px;
}

@media (min-width: 1024px) {
    .landing-container {
        width: 75%;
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

.marquee-mask::before,
.marquee-mask::after {
    content: '';
    position: absolute;
    top: 0;
    bottom: 0;
    z-index: 1;
    width: 140px;
    pointer-events: none;
}

.marquee-mask::before {
    left: 0;
    background: linear-gradient(to right, var(--color-base-200), transparent);
}

.marquee-mask::after {
    right: 0;
    background: linear-gradient(to left, var(--color-base-200), transparent);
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
