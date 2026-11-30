<script setup lang="ts">
import { computed, ref } from 'vue'
import ModalShell from '../layout/ModalShell.vue'

const props = defineProps<{
    open: boolean
    machineId: string
    payload: Record<string, unknown> | null
    loading: boolean
}>()

const emit = defineEmits<{
    (e: 'close'): void
}>()

const copied = ref(false)
const prettyJson = computed(() => (props.payload ? JSON.stringify(props.payload, null, 2) : ''))
const byteSize = computed(() => new TextEncoder().encode(prettyJson.value).length)

async function copyPayload() {
    try {
        await navigator.clipboard.writeText(prettyJson.value)
        copied.value = true
        setTimeout(() => {
            copied.value = false
        }, 1800)
    } catch {
        // ignore
    }
}
</script>

<template>
    <ModalShell
        :open="open"
        title="下发期望状态"
        :subtitle="`${machineId} 当前会收到的完整 sync_nodes 帧`"
        width="max-w-3xl"
        body-class="p-0"
        @close="emit('close')">
        <template #head-actions>
            <button
                class="btn btn-sm h-7 min-h-7 px-2.5 text-[11.5px] font-normal"
                :disabled="!prettyJson"
                @click="copyPayload">
                {{ copied ? '已复制' : '复制 JSON' }}
            </button>
        </template>

        <div v-if="loading" class="flex flex-col items-center gap-3 py-16">
            <span class="loading loading-spinner loading-sm text-primary" />
            <span class="sub">正在读取期望状态</span>
        </div>

        <div v-else class="flex flex-col">
            <div class="flex items-center gap-3 border-b border-base-300/60 bg-base-200/50 px-5 py-1.5">
                <span class="micro">frame · sync_nodes</span>
                <span class="num text-[11px] text-base-content/70">
                    {{ prettyJson.split('\n').length }} 行 · {{ byteSize }} B
                </span>
            </div>
            <pre
                class="max-h-[58vh] overflow-auto px-5 py-4 text-[11.5px] leading-relaxed"><code class="num">{{ prettyJson }}</code></pre>
        </div>

        <template #footer>
            <button class="btn btn-sm h-8 min-h-8 px-3.5 text-[12px] font-normal" @click="emit('close')">关闭</button>
        </template>
    </ModalShell>
</template>
