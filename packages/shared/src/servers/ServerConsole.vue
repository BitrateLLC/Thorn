<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { PopoverContent, PopoverPortal, PopoverRoot, PopoverTrigger } from 'reka-ui'
import { useI18n } from '@thorn/i18n'
import { errorText } from '@thorn/i18n/server'
import type { IdcConsoleView } from '@thorn/api/models'
import { RFB, canType, typeText } from './screen'

/** 整个窗口显示一台云主机的屏幕 */
const props = defineProps<{ name: string; connect: () => Promise<IdcConsoleView> }>()

const { t } = useI18n()

const page = ref<HTMLElement | null>(null)
const screen = ref<HTMLElement | null>(null)
const rfb = shallowRef<RFB | null>(null)
const state = ref<'connecting' | 'open' | 'closed'>('connecting')
const failure = ref('')
let left = false

async function open() {
    close()
    state.value = 'connecting'
    failure.value = ''
    try {
        const { path, password } = await props.connect()
        if (left) return
        const url = new URL(path, window.location.href)
        url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:'
        const it = new RFB(screen.value!, url.href, { credentials: { password } })
        it.scaleViewport = true
        it.background = 'transparent'
        it.addEventListener('connect', () => {
            state.value = 'open'
            it.focus({ preventScroll: true })
        })
        it.addEventListener('disconnect', () => {
            if (rfb.value !== it) return
            rfb.value = null
            state.value = 'closed'
        })
        rfb.value = it
    } catch (err) {
        failure.value = errorText(err)
        state.value = 'closed'
    }
}
function close() {
    const it = rfb.value
    rfb.value = null
    it?.disconnect()
}
onMounted(open)
onBeforeUnmount(() => {
    left = true
    close()
})

const typing = ref(false)
const text = ref('')
const typable = computed(() => canType(text.value))
async function type() {
    const it = rfb.value
    if (!it || !text.value || !typable.value) return
    typing.value = false
    const typed = text.value
    text.value = ''
    await nextTick()
    await typeText(it, typed)
    it.focus({ preventScroll: true })
}

const full = ref(false)
const onFull = () => (full.value = document.fullscreenElement !== null)
onMounted(() => document.addEventListener('fullscreenchange', onFull))
onBeforeUnmount(() => document.removeEventListener('fullscreenchange', onFull))
const toggleFull = () =>
    void (full.value ? document.exitFullscreen() : page.value?.requestFullscreen())?.catch(() => undefined)

const BUTTON =
    'h-8 rounded-md px-3 text-[13px] text-white/80 transition-colors enabled:hover:bg-white/10 enabled:hover:text-white disabled:opacity-40'
</script>

<template>
    <div ref="page" class="flex h-dvh flex-col bg-[#0b0d11] text-white">
        <header class="flex shrink-0 flex-wrap items-center gap-x-1 gap-y-1 border-b border-white/10 px-3 py-2">
            <span
                class="mx-2 h-2 w-2 shrink-0 rounded-full"
                :class="{ connecting: 'bg-amber-400', open: 'bg-green-500', closed: 'bg-red-500' }[state]" />
            <h1 class="mr-auto min-w-0 truncate text-[14px] font-medium">{{ name || t('server.console') }}</h1>
            <button type="button" :class="BUTTON" :disabled="state !== 'open'" @click="rfb?.sendCtrlAltDel()">
                Ctrl+Alt+Del
            </button>
            <PopoverRoot v-model:open="typing">
                <PopoverTrigger :class="BUTTON" :disabled="state !== 'open'">{{ t('server.console.paste') }}</PopoverTrigger>
                <PopoverPortal :to="page ?? undefined">
                    <PopoverContent
                        align="end"
                        :side-offset="6"
                        class="z-50 w-80 rounded-lg border border-base-300 bg-base-100 p-3 text-base-content shadow-xl">
                        <form class="flex flex-col gap-2.5" @submit.prevent="type">
                            <textarea
                                v-model="text"
                                rows="4"
                                class="textarea num w-full text-[13px]"
                                spellcheck="false"
                                :aria-label="t('server.console.pasteText')"
                                :placeholder="t('server.console.pasteText')" />
                            <p v-if="!typable" class="text-[12.5px] text-error" role="alert">
                                {{ t('server.console.ascii') }}
                            </p>
                            <button
                                type="submit"
                                class="btn btn-primary btn-sm self-end"
                                :disabled="!text || !typable">
                                {{ t('server.console.send') }}
                            </button>
                        </form>
                    </PopoverContent>
                </PopoverPortal>
            </PopoverRoot>
            <button type="button" :class="BUTTON" @click="toggleFull">
                {{ t(full ? 'server.console.leaveFullscreen' : 'server.console.fullscreen') }}
            </button>
        </header>
        <div class="relative min-h-0 flex-1">
            <div ref="screen" class="absolute inset-0" />
            <div
                v-if="state !== 'open'"
                class="absolute inset-0 flex flex-col items-center justify-center gap-4 bg-[#0b0d11]/80 text-[14px]"
                role="status">
                <template v-if="state === 'connecting'">
                    <span class="loading loading-spinner" />
                    {{ t('server.console.connecting') }}
                </template>
                <template v-else>
                    <p class="px-6 text-center">{{ failure || t('server.console.closed') }}</p>
                    <button type="button" class="btn btn-primary btn-sm h-9 px-4" @click="open">
                        {{ t('server.console.reconnect') }}
                    </button>
                </template>
            </div>
        </div>
    </div>
</template>
