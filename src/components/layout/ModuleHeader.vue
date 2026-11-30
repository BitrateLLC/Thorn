<script setup lang="ts">
defineProps<{
    title: string
}>()
</script>

<template>
    <header class="mx-auto w-full max-w-[1560px] px-4 pt-4 lg:px-5">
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
