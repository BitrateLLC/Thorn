<script setup lang="ts">
import { computed } from 'vue'
import { OS_LOGOS } from '../../shared/constants/osLogos'

/** 操作系统标志：品牌色方块 + 发行版图形，认不出时显示通用主机图标 */
const props = defineProps<{
    os: string | null | undefined
    osName?: string | null
    arch?: string | null
}>()

const logo = computed(() => {
    // 先看发行版名称，再看系统类型
    for (const text of [props.osName, props.os]) {
        const v = text?.toLowerCase()
        const hit = v && OS_LOGOS.find((l) => l.match.test(v))
        if (hit) return hit
    }
    return null
})

const titleText = computed(() => {
    const label = props.osName || props.os || '未知系统'
    return `${label}${props.arch ? ` / ${props.arch}` : ''}`
})
</script>

<template>
    <span
        class="inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-[5px]"
        :class="logo ? 'ring-1 ring-base-content/10' : 'bg-base-content/10 text-base-content/65'"
        :style="logo ? { backgroundColor: logo.bg, color: logo.fg ?? '#fff' } : undefined"
        :title="titleText">
        <svg v-if="logo" viewBox="0 0 24 24" class="h-3.5 w-3.5" fill="currentColor" role="img" :aria-label="logo.name">
            <path :d="logo.path" />
        </svg>
        <svg v-else viewBox="0 0 24 24" class="h-3.5 w-3.5" role="img" aria-label="系统">
            <rect x="3.5" y="5" width="17" height="6" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.6" />
            <rect x="3.5" y="13" width="17" height="6" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.6" />
            <path d="M7 8h.01M7 16h.01" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
        </svg>
    </span>
</template>
