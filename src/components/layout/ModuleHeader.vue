<script setup lang="ts">
defineProps<{
    title: string
}>()
</script>

<template>
    <header class="page-shell pt-4">
        <div class="flex min-h-8 items-center justify-between gap-4">
            <div class="flex min-w-0 items-center gap-2.5">
                <h1 class="truncate text-[18px] leading-6 font-semibold text-base-content">{{ title }}</h1>
                <slot name="badge" />
            </div>

            <div v-if="$slots.actions" class="flex items-center gap-2">
                <slot name="actions" />
            </div>
        </div>
    </header>
</template>
