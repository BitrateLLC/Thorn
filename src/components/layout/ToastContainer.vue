<script setup lang="ts">
import type { ToastItem } from '../../composables/useToast'

defineProps<{
    toasts: ToastItem[]
}>()

function dotClass(kind: ToastItem['kind']): string {
    switch (kind) {
        case 'success':
            return 'dot-live'
        case 'warning':
            return 'dot-warn'
        case 'error':
            return 'dot-error'
        default:
            return 'bg-info'
    }
}
</script>

<template>
    <div
        class="pointer-events-none fixed right-4 bottom-[4.5rem] z-50 md:bottom-4 flex w-[min(92vw,340px)] flex-col gap-2">
        <div
            v-for="t in toasts"
            :key="t.id"
            class="rise flex items-start gap-2.5 rounded-lg border border-base-content/10 bg-base-100/80 px-3 py-2.5 shadow-xl backdrop-blur-xl">
            <span class="dot mt-[5px]" :class="dotClass(t.kind)" />
            <p class="flex-1 text-[12px] leading-relaxed text-base-content/85">{{ t.text }}</p>
        </div>
    </div>
</template>
