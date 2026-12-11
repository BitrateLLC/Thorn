<script setup lang="ts">
/** 国旗 + 下拉的语言切换。后台顶栏用 sm，前台页头用 md。 */
import {
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuPortal,
    DropdownMenuRoot,
    DropdownMenuTrigger,
} from 'reka-ui'
import { useToast } from '../../composables/useToast'
import { locale, setLocale, useI18n, type Locale } from '../../i18n'
import LocaleFlag from './LocaleFlag.vue'

withDefaults(defineProps<{ size?: 'sm' | 'md' }>(), { size: 'sm' })

const { t } = useI18n()
const { pushToast } = useToast()

const OPTIONS: { value: Locale; label: string }[] = [
    { value: 'zh', label: 'topbar.langZh' },
    { value: 'en', label: 'topbar.langEn' },
]

function select(next: Locale) {
    if (next === locale.value) return
    setLocale(next)
    pushToast('info', t('topbar.langSwitched'))
}
</script>

<template>
    <DropdownMenuRoot :modal="false">
        <DropdownMenuTrigger as-child>
            <button
                type="button"
                class="flex items-center transition-colors"
                :class="
                    size === 'md'
                        ? 'h-10 gap-1.5 rounded-xl px-2.5 hover:bg-base-content/[0.06]'
                        : 'h-8 gap-1 rounded-md px-2 hover:bg-base-200'
                "
                :title="t('topbar.langTitle')"
                :aria-label="t('topbar.langTitle')">
                <LocaleFlag :locale="locale" :class="size === 'md' && 'scale-115'" />
                <svg
                    viewBox="0 0 24 24"
                    class="h-3 w-3 text-base-content/45"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="2.2"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    aria-hidden="true">
                    <path d="m6 9 6 6 6-6" />
                </svg>
            </button>
        </DropdownMenuTrigger>
        <DropdownMenuPortal>
            <DropdownMenuContent
                align="end"
                :side-offset="4"
                class="z-50 w-40 rounded-lg border border-base-300 bg-base-100 p-1 shadow-lg"
                :class="size === 'md' ? 'text-[14px]' : 'text-[12.5px]'">
                <DropdownMenuItem
                    v-for="o in OPTIONS"
                    :key="o.value"
                    class="ui-menu-item"
                    :class="locale === o.value ? 'font-medium text-primary' : ''"
                    @select="select(o.value)">
                    <LocaleFlag :locale="o.value" />
                    {{ t(o.label) }}
                </DropdownMenuItem>
            </DropdownMenuContent>
        </DropdownMenuPortal>
    </DropdownMenuRoot>
</template>
