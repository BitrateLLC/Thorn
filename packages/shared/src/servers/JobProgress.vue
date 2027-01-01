<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from '@thorn/i18n'
import { errorText } from '@thorn/i18n/server'
import type { IdcInstanceView } from '@thorn/api/models'
import { useToast } from '@thorn/ui/useToast'
import { busyText } from '../utils/server'

/** 正在执行的操作：做到哪了，能取消的可以取消；没有操作时什么也不显示 */
const props = defineProps<{ server: IdcInstanceView; cancel: (id: string) => Promise<unknown> }>()

const { t } = useI18n()
const { pushToast } = useToast()
const job = computed(() => (props.server.job?.state === 'open' ? props.server.job : null))
/** 已经请求取消的那个操作；真正停下来要过一会儿 */
const stopping = ref<number>()

async function stop() {
    const id = job.value?.id
    if (!id) return
    stopping.value = id
    try {
        await props.cancel(props.server.id)
    } catch (err) {
        stopping.value = undefined
        pushToast('error', errorText(err))
    }
}
</script>

<template>
    <div v-if="job" class="text-[13.5px]" role="status">
        <div class="flex min-h-7 items-center gap-2 text-warning">
            <span class="loading loading-spinner loading-xs" aria-hidden="true" />
            <span class="num">{{ stopping === job.id ? t('server.cancelling') : busyText(server) }}</span>
            <button
                v-if="job.can_cancel"
                type="button"
                class="act ml-auto !text-[13px] !text-primary disabled:opacity-45"
                :disabled="stopping === job.id"
                @click="stop">
                {{ t('server.cancel') }}
            </button>
        </div>
        <div
            v-if="job.percent !== null"
            class="mt-1.5 h-1.5 overflow-hidden rounded-full bg-base-content/8"
            role="progressbar"
            :aria-label="busyText(server)"
            :aria-valuenow="job.percent"
            aria-valuemin="0"
            aria-valuemax="100">
            <div
                class="h-full rounded-full bg-primary transition-[width] duration-500"
                :style="{ width: `${job.percent}%` }" />
        </div>
    </div>
</template>
