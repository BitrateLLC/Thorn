<script setup lang="ts">
/**
 * 登录 / 注册 / 初始化页的公共外壳：
 * 宽屏左侧是品牌区（按场景换标题和要点），右侧是表单；窄屏只保留表单和顶部小标识。
 */
import { computed } from 'vue'
import { RouterLink } from 'vue-router'
import { useTheme } from '../../composables/useTheme'

const props = defineProps<{
    variant: 'admin' | 'portal' | 'setup'
    title: string
    subtitle?: string
}>()

const { theme, setTheme } = useTheme()
const isDark = computed(() => theme.value === 'thorn')

const BRAND = {
    admin: {
        eyebrow: '管理控制台',
        headline: ['节点、订阅与权限，', '集中在一处管理。'],
        points: [
            { title: '节点下发与回执', desc: '配置推送到 Rose Agent，失败原因实时回传' },
            { title: '订阅与订单', desc: '套餐、线路与客户端模板统一维护' },
            { title: 'PBAC 权限', desc: '按权限组、区域与来源精细控制后台访问' },
        ],
    },
    portal: {
        eyebrow: '用户门户',
        headline: ['你的订阅、流量', '与到期时间。'],
        points: [
            { title: '一键订阅', desc: '复制订阅链接即可导入常用客户端' },
            { title: '用量透明', desc: '上传、下载与剩余流量随时可查' },
            { title: '自助续费', desc: '在门户内查看订单并完成续费' },
        ],
    },
    setup: {
        eyebrow: '首次启动',
        headline: ['欢迎使用 Thorn，', '先创建管理员。'],
        points: [
            { title: '只需一次', desc: '创建完成后此页面自动关闭' },
            { title: '完整权限', desc: '账户属于内置管理员组，可管理全部资源' },
            { title: '随时可改', desc: '登录后可在个人资料中修改密码' },
        ],
    },
} as const

const brand = computed(() => BRAND[props.variant])
</script>

<template>
    <div class="auth-root grid min-h-screen bg-base-200 lg:grid-cols-[minmax(0,5fr)_minmax(0,6fr)]">
        <!-- 品牌区（宽屏） -->
        <aside
            class="auth-brand brand-tint-bg relative hidden overflow-hidden border-r border-base-300 lg:flex lg:flex-col">
            <div class="auth-grid pointer-events-none absolute inset-0" aria-hidden="true" />
            <div class="auth-glow auth-glow-a pointer-events-none absolute" aria-hidden="true" />
            <div class="auth-glow auth-glow-b pointer-events-none absolute" aria-hidden="true" />
            <svg viewBox="0 0 24 24" class="auth-watermark pointer-events-none absolute" aria-hidden="true">
                <path d="M12 1.6 22.4 12 12 22.4 1.6 12Z" fill="none" stroke="currentColor" stroke-width="0.35" />
                <path d="M12 6.2 17.8 12 12 17.8 6.2 12Z" fill="none" stroke="currentColor" stroke-width="0.35" />
            </svg>

            <div class="relative flex flex-1 flex-col px-12 py-10 xl:px-16">
                <RouterLink to="/" class="flex w-fit items-center gap-2.5" aria-label="返回 Thorn 首页">
                    <svg viewBox="0 0 24 24" class="h-7 w-7 shrink-0" aria-hidden="true">
                        <defs>
                            <linearGradient
                                id="auth-mark"
                                x1="3.5"
                                y1="2.5"
                                x2="20.5"
                                y2="21.5"
                                gradientUnits="userSpaceOnUse">
                                <stop stop-color="#ffd79a" />
                                <stop offset="1" stop-color="#df7c1e" />
                            </linearGradient>
                        </defs>
                        <path d="M12 1.6 22.4 12 12 22.4 1.6 12Z" fill="url(#auth-mark)" />
                        <path d="M12 6.2 17.8 12 12 17.8 6.2 12Z" fill="#0c0f14" fill-opacity="0.62" />
                    </svg>
                    <span class="text-[17px] font-semibold tracking-tight">Thorn</span>
                </RouterLink>

                <div class="my-auto max-w-[420px] py-12">
                    <p class="text-[12.5px] font-semibold tracking-[0.14em] text-primary uppercase">
                        {{ brand.eyebrow }}
                    </p>
                    <h2 class="mt-3 text-[32px] leading-[1.25] font-semibold tracking-tight xl:text-[38px]">
                        {{ brand.headline[0] }}
                        <br />
                        <span class="brand-gradient-text">{{ brand.headline[1] }}</span>
                    </h2>
                    <ul class="mt-9 flex flex-col gap-5">
                        <li v-for="p in brand.points" :key="p.title" class="flex gap-3">
                            <span
                                class="mt-[3px] flex h-[18px] w-[18px] shrink-0 items-center justify-center rounded-full bg-primary/12 text-primary">
                                <svg
                                    viewBox="0 0 24 24"
                                    class="h-3 w-3"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="2.6"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    aria-hidden="true">
                                    <path d="m5 12.5 4.5 4.5L19 7.5" />
                                </svg>
                            </span>
                            <div>
                                <div class="text-[15px] font-medium">{{ p.title }}</div>
                                <div class="mt-0.5 text-[13.5px] leading-relaxed text-base-content/60">
                                    {{ p.desc }}
                                </div>
                            </div>
                        </li>
                    </ul>
                </div>

                <p class="text-[12.5px] text-base-content/45">Thorn · Rose 代理控制面板</p>
            </div>
        </aside>

        <!-- 表单区 -->
        <main class="flex min-h-screen flex-col">
            <div class="flex items-center justify-between px-5 pt-5 sm:px-8 sm:pt-6">
                <RouterLink to="/" class="flex items-center gap-2 lg:invisible" aria-label="返回 Thorn 首页">
                    <svg viewBox="0 0 24 24" class="h-6 w-6 shrink-0" aria-hidden="true">
                        <path d="M12 1.6 22.4 12 12 22.4 1.6 12Z" fill="#df7c1e" />
                        <path d="M12 6.2 17.8 12 12 17.8 6.2 12Z" fill="#0c0f14" fill-opacity="0.62" />
                    </svg>
                    <span class="text-[15px] font-semibold tracking-tight">Thorn</span>
                </RouterLink>
                <button
                    type="button"
                    class="flex h-8 w-8 items-center justify-center rounded-md text-base-content/55 transition-colors hover:bg-base-content/[0.06] hover:text-base-content"
                    :aria-label="isDark ? '切换到浅色主题' : '切换到深色主题'"
                    :title="isDark ? '浅色主题' : '深色主题'"
                    @click="setTheme(isDark ? 'thorn-light' : 'thorn')">
                    <svg
                        v-if="isDark"
                        viewBox="0 0 24 24"
                        class="h-[17px] w-[17px]"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.7"
                        stroke-linecap="round"
                        aria-hidden="true">
                        <circle cx="12" cy="12" r="4" />
                        <path
                            d="M12 2.5v2M12 19.5v2M4.6 4.6l1.4 1.4M18 18l1.4 1.4M2.5 12h2M19.5 12h2M4.6 19.4 6 18M18 6l1.4-1.4" />
                    </svg>
                    <svg
                        v-else
                        viewBox="0 0 24 24"
                        class="h-[17px] w-[17px]"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.7"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        aria-hidden="true">
                        <path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5Z" />
                    </svg>
                </button>
            </div>

            <div class="flex flex-1 items-center justify-center px-5 py-10 sm:px-8">
                <div class="rise w-full max-w-[400px]">
                    <h1 class="text-[26px] font-semibold tracking-tight">{{ title }}</h1>
                    <p v-if="subtitle" class="mt-2 text-[14px] leading-relaxed text-base-content/60">
                        {{ subtitle }}
                    </p>
                    <slot />
                </div>
            </div>

            <div v-if="$slots.footer" class="px-5 pb-6 text-center text-[13px] text-base-content/60 sm:px-8">
                <slot name="footer" />
            </div>
        </main>
    </div>
</template>

<style scoped>
/* 细网格底纹，向右下渐隐 */
.auth-grid {
    background-image:
        linear-gradient(color-mix(in oklab, var(--color-base-content) 9%, transparent) 1px, transparent 1px),
        linear-gradient(90deg, color-mix(in oklab, var(--color-base-content) 9%, transparent) 1px, transparent 1px);
    background-size: 56px 56px;
    mask-image: radial-gradient(ellipse 90% 70% at 30% 40%, #000 30%, transparent 78%);
}

.auth-glow {
    aspect-ratio: 1;
    border-radius: 9999px;
    filter: blur(64px);
}

/* 与首页 Hero 相同的蓝 / 紫光晕 */
.auth-glow-a {
    left: -16%;
    top: -18%;
    width: 72%;
    background: color-mix(in oklab, var(--color-primary) 30%, transparent);
}

.auth-glow-b {
    right: -22%;
    bottom: -20%;
    width: 70%;
    background: color-mix(in oklab, #a855f7 22%, transparent);
}

.auth-watermark {
    right: -14%;
    bottom: -16%;
    width: 62%;
    color: color-mix(in oklab, var(--color-base-content) 9%, transparent);
}
</style>
