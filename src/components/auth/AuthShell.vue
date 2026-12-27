<script setup lang="ts">
/**
 * 登录 / 注册 / 初始化页的公共外壳：
 * 宽屏左侧是品牌区（按场景换标题和要点），右侧是表单；窄屏只保留表单和顶部小标识。
 */
import { computed } from 'vue'
import { RouterLink } from 'vue-router'
import { siteName } from '../../composables/useSite'
import { useTheme } from '../../composables/useTheme'
import { useI18n } from '../../i18n'
import LocaleMenu from '../common/LocaleMenu.vue'

const props = defineProps<{
    variant: 'admin' | 'portal' | 'setup'
    title: string
    subtitle?: string
}>()

const { t } = useI18n()
const { theme, setTheme } = useTheme()
const isDark = computed(() => theme.value === 'thorn')

/** 品牌区文案的 key 前缀，见 i18n/auth.ts */
const brand = computed(() => `auth.brand.${props.variant}`)
</script>

<template>
    <div class="auth-root grid min-h-screen bg-base-200 lg:grid-cols-[minmax(0,5fr)_minmax(0,6fr)]">
        <!-- 品牌区（宽屏） -->
        <aside
            class="auth-brand brand-tint-bg relative hidden overflow-hidden border-r border-base-300 lg:flex lg:flex-col">
            <div class="auth-grid pointer-events-none absolute inset-0" aria-hidden="true" />
            <svg viewBox="0 0 24 24" class="auth-watermark pointer-events-none absolute" aria-hidden="true">
                <path d="M12 1.6 22.4 12 12 22.4 1.6 12Z" fill="none" stroke="currentColor" stroke-width="0.35" />
                <path d="M12 6.2 17.8 12 12 17.8 6.2 12Z" fill="none" stroke="currentColor" stroke-width="0.35" />
            </svg>

            <div class="relative flex flex-1 flex-col px-12 py-10 xl:px-16">
                <RouterLink to="/" class="flex w-fit items-center gap-2.5" :aria-label="t('auth.home')">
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
                    <span class="text-[17px] font-semibold tracking-tight">{{ siteName }}</span>
                </RouterLink>

                <div class="my-auto max-w-[420px] py-12">
                    <p class="text-[12.5px] font-semibold tracking-[0.14em] text-primary uppercase">
                        {{ t(`${brand}.eyebrow`) }}
                    </p>
                    <h2 class="mt-3 text-[32px] leading-[1.25] font-semibold tracking-tight xl:text-[38px]">
                        {{ t(`${brand}.line1`) }}
                        <br />
                        <span class="text-primary">{{ t(`${brand}.line2`) }}</span>
                    </h2>
                    <ul class="mt-9 flex flex-col gap-5">
                        <li v-for="i in 3" :key="i" class="flex gap-3">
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
                                <div class="text-[15px] font-medium">{{ t(`${brand}.p${i}`) }}</div>
                                <div class="mt-0.5 text-[13.5px] leading-relaxed text-base-content/60">
                                    {{ t(`${brand}.p${i}.desc`) }}
                                </div>
                            </div>
                        </li>
                    </ul>
                </div>

                <p class="text-[12.5px] text-base-content/45">{{ t(`${brand}.tagline`) }}</p>
            </div>
        </aside>

        <!-- 表单区 -->
        <main class="flex min-h-screen flex-col">
            <div class="flex items-center justify-between px-5 pt-5 sm:px-8 sm:pt-6">
                <RouterLink to="/" class="flex items-center gap-2 lg:invisible" :aria-label="t('auth.home')">
                    <svg viewBox="0 0 24 24" class="h-6 w-6 shrink-0" aria-hidden="true">
                        <path d="M12 1.6 22.4 12 12 22.4 1.6 12Z" fill="#df7c1e" />
                        <path d="M12 6.2 17.8 12 12 17.8 6.2 12Z" fill="#0c0f14" fill-opacity="0.62" />
                    </svg>
                    <span class="text-[15px] font-semibold tracking-tight">{{ siteName }}</span>
                </RouterLink>
                <div class="flex items-center gap-1">
                    <button
                        type="button"
                        class="flex h-10 w-10 items-center justify-center rounded-xl text-base-content/55 transition-colors hover:bg-base-content/[0.06] hover:text-base-content"
                        :aria-label="t(isDark ? 'topbar.themeToLight' : 'topbar.themeToDark')"
                        :title="t(isDark ? 'topbar.themeToLight' : 'topbar.themeToDark')"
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
                    <LocaleMenu size="md" />
                </div>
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
        linear-gradient(color-mix(in oklab, var(--color-base-content) 6%, transparent) 1px, transparent 1px),
        linear-gradient(90deg, color-mix(in oklab, var(--color-base-content) 6%, transparent) 1px, transparent 1px);
    background-size: 56px 56px;
    mask-image: radial-gradient(ellipse 90% 70% at 30% 40%, #000 30%, transparent 78%);
}

.auth-watermark {
    right: -14%;
    bottom: -16%;
    width: 62%;
    color: color-mix(in oklab, var(--color-base-content) 9%, transparent);
}
</style>
