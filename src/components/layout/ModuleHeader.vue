<script setup lang="ts">
defineProps<{
    title: string
}>()
</script>

<template>
    <header class="page-shell pt-4">
        <div class="flex flex-wrap items-center justify-between gap-4">
            <div class="flex min-w-0 flex-wrap items-baseline gap-x-2.5 gap-y-1">
                <h1 class="text-[17px] font-semibold leading-tight tracking-tight">{{ title }}</h1>
                <slot name="badge" />
            </div>

            <div v-if="$slots.actions" class="flex items-center gap-2">
                <slot name="actions" />
            </div>
        </div>
    </header>
</template>
