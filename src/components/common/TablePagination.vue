<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from '../../i18n'
import Select from '../ui/Select.vue'

/**
 * 表格分页条：统计、每页条数、翻页。
 * 与 useDataTable 配套使用。
 */
const props = defineProps<{
    total: number
    pageIndex: number
    pageCount: number
    pageSize: number
    canPrev: boolean
    canNext: boolean
    pageSizes?: number[]
}>()

const emit = defineEmits<{
    (e: 'update:pageSize', v: number): void
    (e: 'prev'): void
    (e: 'next'): void
}>()

const { t } = useI18n()

const sizeModel = computed({
    get: () => props.pageSize,
    set: (v: number) => emit('update:pageSize', v),
})

const sizes = computed(() => props.pageSizes ?? [10, 20, 50])
</script>

<template>
    <div
        class="flex flex-wrap items-center justify-between gap-2 border-t border-base-300 px-5 py-3 text-[13px] text-base-content/60">
        <div class="flex items-center gap-2">
            <span class="num">{{ t('table.total', { n: total }) }}</span>
            <Select
                v-model="sizeModel"
                size="md"
                class="w-[76px]"
                :options="sizes.map((n) => ({ value: n, label: String(n) }))"
                :aria-label="t('table.perPage')" />
        </div>
        <div class="flex items-center gap-1.5">
            <button
                type="button"
                class="act border border-base-300/70 px-3 py-1.5 text-[13px]"
                :disabled="!canPrev"
                @click="emit('prev')">
                {{ t('table.prev') }}
            </button>
            <span class="num px-1">{{ t('table.page', { p: pageIndex + 1, t: pageCount }) }}</span>
            <button
                type="button"
                class="act border border-base-300/70 px-3 py-1.5 text-[13px]"
                :disabled="!canNext"
                @click="emit('next')">
                {{ t('table.next') }}
            </button>
        </div>
    </div>
</template>
