<script setup lang="ts">
import { DialogContent, DialogDescription, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from 'reka-ui'
import { useI18n } from '../../i18n'

withDefaults(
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

const { t } = useI18n()

const emit = defineEmits<{
    (e: 'close'): void
}>()

/** 弹窗里有 data-autofocus 的输入框时，打开后直接聚焦它，而不是右上角的关闭按钮 */
function handleAutoFocus(e: Event) {
    const field = (e.target as HTMLElement | null)?.querySelector<HTMLElement>('[data-autofocus]')
    if (!field) return
    e.preventDefault()
    field.focus()
}

/** 弹窗打开时页面的滚动条还在，滚轮和触摸只允许滚动弹窗里还能滚的区域，不带动背后的页面 */
function keepPageStill(e: WheelEvent | TouchEvent) {
    const wheel = e instanceof WheelEvent
    if (wheel && (e.ctrlKey || Math.abs(e.deltaX) > Math.abs(e.deltaY))) return
    if (!wheel && e.touches.length > 1) return
    const root = e.currentTarget as HTMLElement
    for (let el = e.target as Element | null; el && root.contains(el); el = el.parentElement) {
        const room = el.scrollHeight - el.clientHeight
        if (room < 1 || !/auto|scroll/.test(getComputedStyle(el).overflowY)) continue
        if (!wheel || (e.deltaY < 0 ? el.scrollTop > 0 : el.scrollTop < room - 1)) return
    }
    if (e.cancelable) e.preventDefault()
}

function handleOpenChange(next: boolean) {
    if (!next) emit('close')
}
</script>

<template>
    <DialogRoot :open="open" @update:open="handleOpenChange">
        <DialogPortal>
            <DialogOverlay
                class="modal-overlay fixed inset-0 z-50 bg-black/50"
                @wheel="keepPageStill"
                @touchmove="keepPageStill" />
            <DialogContent
                class="modal-panel fixed top-1/2 left-1/2 z-50 flex max-h-[85vh] w-11/12 -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-lg border border-base-300 bg-base-100 shadow-xl outline-none"
                :class="width"
                @open-auto-focus="handleAutoFocus"
                @wheel="keepPageStill"
                @touchmove="keepPageStill">
                <header class="flex shrink-0 items-center justify-between gap-4 border-b border-base-300/70 px-4 py-3">
                    <div class="min-w-0">
                        <DialogTitle class="truncate text-[13.5px] font-semibold leading-tight tracking-tight">
                            {{ title }}
                        </DialogTitle>
                        <DialogDescription v-if="subtitle" class="sub mt-1 truncate">
                            {{ subtitle }}
                        </DialogDescription>
                    </div>
                    <div class="flex shrink-0 items-center gap-1.5">
                        <slot name="head-actions" />
                        <button
                            class="-mr-1 flex h-7 w-7 items-center justify-center rounded-md text-base-content/60 transition-colors hover:bg-base-200 hover:text-base-content"
                            :aria-label="t('common.close')"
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

                <div class="min-h-0 flex-1 overflow-y-auto overscroll-contain" :class="bodyClass">
                    <slot />
                </div>

                <footer
                    v-if="$slots.footer"
                    class="flex shrink-0 items-center justify-end gap-2 border-t border-base-300/70 bg-base-200/50 px-4 py-2.5">
                    <slot name="footer" />
                </footer>
            </DialogContent>
        </DialogPortal>
    </DialogRoot>
</template>
