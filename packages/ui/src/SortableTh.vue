<script setup lang="ts">
/** 可排序的表头单元格，与 useDataTable 的 sortDir / toggleSort 配套使用。 */
defineProps<{
    label: string
    dir: 'asc' | 'desc' | false
    /** 表头旁的 ? 说明，悬停显示 */
    hint?: string
}>()

const emit = defineEmits<{
    (e: 'toggle'): void
}>()
</script>

<template>
    <th class="th" :aria-sort="dir === 'asc' ? 'ascending' : dir === 'desc' ? 'descending' : 'none'">
        <button
            type="button"
            class="group flex items-center gap-1 transition-colors hover:text-base-content"
            :class="dir && 'text-base-content'"
            @click="emit('toggle')">
            {{ label }}
            <svg
                v-if="hint"
                viewBox="0 0 24 24"
                class="h-3.5 w-3.5 opacity-60"
                fill="none"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                :aria-label="hint">
                <title>{{ hint }}</title>
                <circle cx="12" cy="12" r="8.5" />
                <path d="M9.8 9.6a2.3 2.3 0 1 1 3.3 2.1c-.7.4-1.1.9-1.1 1.6v.4M12 16.6h.01" />
            </svg>
            <svg
                viewBox="0 0 24 24"
                class="h-3.5 w-3.5 transition"
                :class="[
                    dir ? 'text-primary' : 'opacity-0 group-hover:opacity-50 group-focus-visible:opacity-50',
                    dir === 'asc' && 'rotate-180',
                ]"
                fill="none"
                stroke="currentColor"
                stroke-width="2.2"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true">
                <path d="M12 5v14M6.5 13.5 12 19l5.5-5.5" />
            </svg>
        </button>
    </th>
</template>
