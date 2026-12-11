<script setup lang="ts">
/** 可排序的表头单元格，与 useDataTable 的 sortDir / toggleSort 配套使用。 */
defineProps<{
    label: string
    dir: 'asc' | 'desc' | false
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
