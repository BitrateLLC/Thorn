<script setup lang="ts" generic="T extends { kind: string; label: string }">
/** 添加登录方式 / 支付方式的第一步：从列表里选一种。图标用 icon 插槽，note 是名称后面的简短限制。 */
defineProps<{
    items: T[]
    note?: (item: T) => string
}>()
const emit = defineEmits<{ (e: 'pick', item: T): void }>()
</script>

<template>
    <ul class="-mx-2.5 flex flex-col gap-0.5">
        <li v-for="item in items" :key="item.kind">
            <button
                type="button"
                class="group flex w-full items-center gap-3.5 rounded-lg px-2.5 py-2.5 text-left transition-colors hover:bg-base-content/[0.05]"
                @click="emit('pick', item)">
                <span
                    class="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-base-content/[0.06] text-base-content/85"
                    aria-hidden="true">
                    <slot name="icon" :kind="item.kind" />
                </span>
                <span class="min-w-0 flex-1 truncate text-[14px] font-medium">{{ item.label }}</span>
                <span v-if="note?.(item)" class="shrink-0 text-[12px] text-base-content/50">{{ note(item) }}</span>
                <svg
                    viewBox="0 0 24 24"
                    class="h-4 w-4 shrink-0 text-base-content/30 transition-colors group-hover:text-base-content/70"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.8"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    aria-hidden="true">
                    <path d="m9.5 6 6 6-6 6" />
                </svg>
            </button>
        </li>
    </ul>
</template>
