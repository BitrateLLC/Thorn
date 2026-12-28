<script setup lang="ts">
import { computed } from 'vue'

/** 资源用量：名称 + 明细 + 百分比，下方一条进度条；超过 60% / 85% 变色 */
const props = defineProps<{
    label: string
    detail: string
    pct: number | null
}>()

const barClass = computed(() => {
    const v = props.pct ?? 0
    if (v >= 85) return 'bg-error'
    if (v >= 60) return 'bg-warning'
    return 'bg-primary'
})
</script>

<template>
    <div class="min-w-0">
        <div class="flex items-baseline gap-2">
            <span class="shrink-0 text-[13px] font-medium text-base-content/85">{{ label }}</span>
            <span class="num min-w-0 flex-1 truncate text-[12.5px] text-base-content/60" :title="detail">
                {{ detail }}
            </span>
            <span class="num shrink-0 text-[13.5px] font-semibold">
                {{ pct === null ? '—' : `${pct.toFixed(pct < 10 ? 1 : 0)}%` }}
            </span>
        </div>
        <div class="mt-1.5 h-1.5 overflow-hidden rounded-full bg-base-content/8">
            <div
                class="h-full rounded-full transition-[width] duration-500"
                :class="barClass"
                :style="{ width: `${pct ?? 0}%` }" />
        </div>
    </div>
</template>
