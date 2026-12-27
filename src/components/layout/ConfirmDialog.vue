<script setup lang="ts">
import { DialogContent, DialogDescription, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from 'reka-ui'
import { ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { useConfirm } from '../../composables/useConfirm'
import { useI18n } from '../../i18n'
import { keepPageStill } from '../../shared/utils/scroll'

/**
 * 全站唯一的确认框，挂在 App 上；用 useConfirm().confirm() 打开。
 * 它比页面里的弹窗更早挂到 body 上，层级要更高，否则从弹窗里打开时会被压在下面。
 */
const { current, settle } = useConfirm()
const { t } = useI18n()
const route = useRoute()

const cancelButton = ref<HTMLButtonElement | null>(null)
const actionButton = ref<HTMLButtonElement | null>(null)

function handleAutoFocus(e: Event) {
    e.preventDefault()
    ;(current.value?.danger ? cancelButton : actionButton).value?.focus()
}

// 用浏览器后退离开页面时，等于取消
watch(
    () => route.path,
    () => settle(false),
)
</script>

<template>
    <DialogRoot :open="current !== null" @update:open="(v: boolean) => !v && settle(false)">
        <DialogPortal>
            <DialogOverlay
                class="modal-overlay fixed inset-0 z-[100] bg-black/50"
                @wheel="keepPageStill"
                @touchmove="keepPageStill" />
            <DialogContent
                v-if="current"
                role="alertdialog"
                class="modal-panel fixed top-1/2 left-1/2 z-[100] flex max-h-[85vh] w-11/12 max-w-md -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-xl border border-base-300 bg-base-100 shadow-xl outline-none"
                @open-auto-focus="handleAutoFocus"
                @wheel="keepPageStill"
                @touchmove="keepPageStill">
                <div class="min-h-0 overflow-y-auto overscroll-contain p-5">
                    <div class="flex gap-4">
                        <span
                            class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full"
                            :class="current.danger ? 'bg-error/12 text-error' : 'bg-primary/12 text-primary'"
                            aria-hidden="true">
                            <svg
                                viewBox="0 0 24 24"
                                class="h-5 w-5"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="1.8"
                                stroke-linecap="round"
                                stroke-linejoin="round">
                                <path v-if="current.danger" d="M12 4 21 19.5H3ZM12 10v4.2M12 16.9h.01" />
                                <path v-else d="M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17Zm-3.6 8.8 2.5 2.5 4.8-5.2" />
                            </svg>
                        </span>
                        <div class="min-w-0 flex-1">
                            <DialogTitle
                                class="flex min-h-10 items-center text-[15px] leading-snug font-semibold break-words">
                                <span class="min-w-0">{{ current.title }}</span>
                            </DialogTitle>
                            <DialogDescription
                                v-if="current.body"
                                class="mt-0.5 text-[13.5px] leading-relaxed whitespace-pre-line text-base-content/65">
                                {{ current.body }}
                            </DialogDescription>
                        </div>
                    </div>
                    <dl
                        v-if="current.details?.length"
                        class="mt-3.5 flex flex-col gap-2.5 rounded-lg bg-base-content/[0.04] px-3.5 py-3 text-[13px] sm:ml-14">
                        <div v-for="d in current.details" :key="d.label" class="flex justify-between gap-4">
                            <dt class="shrink-0 text-base-content/55">{{ d.label }}</dt>
                            <dd class="num min-w-0 text-right font-medium break-all">{{ d.value }}</dd>
                        </div>
                    </dl>
                </div>
                <footer
                    class="flex shrink-0 justify-end gap-2 border-t border-base-300/70 bg-base-200/50 px-5 py-3">
                    <button
                        ref="cancelButton"
                        type="button"
                        class="btn btn-ghost btn-sm h-9 min-h-9 px-4 text-[13.5px]"
                        @click="settle(false)">
                        {{ current.cancel ?? t('common.cancel') }}
                    </button>
                    <button
                        ref="actionButton"
                        type="button"
                        class="btn btn-sm h-9 min-h-9 px-4 text-[13.5px]"
                        :class="current.danger ? 'btn-error !text-white' : 'btn-primary'"
                        @click="settle(true)">
                        {{ current.action }}
                    </button>
                </footer>
            </DialogContent>
        </DialogPortal>
    </DialogRoot>
</template>
