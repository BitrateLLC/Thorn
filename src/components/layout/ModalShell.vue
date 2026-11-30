<script setup lang="ts">
import { onBeforeUnmount, watch } from 'vue'

const props = withDefaults(
    defineProps<{
        open: boolean
        title: string
        subtitle?: string
        width?: string
        bodyClass?: string
    }>(),
    {
        subtitle: '',
        width: 'max-w-2xl',
        bodyClass: 'px-4 py-3.5',
    },
)

const emit = defineEmits<{
    (e: 'close'): void
}>()

function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') emit('close')
}

watch(
    () => props.open,
    (open) => {
        if (open) {
            window.addEventListener('keydown', onKeydown)
        } else {
            window.removeEventListener('keydown', onKeydown)
        }
    },
    { immediate: true },
)

onBeforeUnmount(() => {
    window.removeEventListener('keydown', onKeydown)
})
</script>

<template>
    <dialog class="modal" :class="{ 'modal-open': open }">
        <div
            class="modal-box flex w-11/12 flex-col overflow-hidden border border-base-content/10 bg-base-100/85 p-0 shadow-2xl backdrop-blur-2xl"
            :class="width">
            <header class="flex shrink-0 items-center justify-between gap-4 border-b border-base-300/70 px-4 py-3">
                <div class="min-w-0">
                    <h3 class="truncate text-[13.5px] font-semibold leading-tight tracking-tight">
                        {{ title }}
                    </h3>
                    <p v-if="subtitle" class="sub mt-1 truncate">
                        {{ subtitle }}
                    </p>
                </div>
                <div class="flex shrink-0 items-center gap-1.5">
                    <slot name="head-actions" />
                    <button
                        class="-mr-1 flex h-7 w-7 items-center justify-center rounded-md text-base-content/60 transition-colors hover:bg-base-300/60 hover:text-base-content"
                        aria-label="关闭"
                        @click="emit('close')">
                        <svg
                            viewBox="0 0 24 24"
                            class="h-4 w-4"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.7"
                            stroke-linecap="round"
                            aria-hidden="true">
                            <path d="M6 6l12 12M18 6 6 18" />
                        </svg>
                    </button>
                </div>
            </header>

            <div class="min-h-0 flex-1 overflow-y-auto" :class="bodyClass">
                <slot />
            </div>

            <footer
                v-if="$slots.footer"
                class="flex shrink-0 items-center justify-end gap-2 border-t border-base-300/70 bg-base-200/50 px-4 py-2.5">
                <slot name="footer" />
            </footer>
        </div>
        <form method="dialog" class="modal-backdrop bg-black/65 backdrop-blur-[2px]" @click="emit('close')">
            <button>close</button>
        </form>
    </dialog>
</template>
