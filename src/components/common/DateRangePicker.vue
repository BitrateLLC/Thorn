<script setup lang="ts">
import { computed } from 'vue'

/**
 * 日期范围选择器：v-model:start / v-model:end。
 * 起止互相约束（开始不得晚于结束，结束不得早于开始）。
 */
const props = defineProps<{
    start: string
    end: string
    size?: 'sm' | 'md'
}>()

const emit = defineEmits<{
    (e: 'update:start', v: string): void
    (e: 'update:end', v: string): void
}>()

const startModel = computed({
    get: () => props.start,
    set: (v: string) => emit('update:start', v),
})
const endModel = computed({
    get: () => props.end,
    set: (v: string) => emit('update:end', v),
})

const inputClass = computed(() =>
    props.size === 'md'
        ? 'input h-8 min-h-8 w-[148px] px-2.5 text-[12px]'
        : 'input input-sm h-7 min-h-7 w-[132px] px-2 text-[11.5px]',
)
</script>

<template>
    <div class="flex items-center gap-1.5">
        <input v-model="startModel" type="date" :max="end" :class="inputClass" />
        <span class="text-[11px] text-base-content/40">–</span>
        <input v-model="endModel" type="date" :min="start" :class="inputClass" />
    </div>
</template>
