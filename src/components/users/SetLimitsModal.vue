<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useToast } from '../../composables/useToast'
import type { UserView } from '../../shared/api/models'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'
import { type LimitChoice, limitValid, limitValue, MBPS } from '../../shared/utils/limits'
import ModalShell from '../layout/ModalShell.vue'
import LimitField from './LimitField.vue'

const props = defineProps<{
    open: boolean
    /** 有订阅的用户 */
    users: UserView[]
}>()

const emit = defineEmits<{
    (e: 'close'): void
    (e: 'saved'): void
}>()

const { pushToast } = useToast()

const keep = (): LimitChoice => ({ mode: 'keep', value: '' })
const speed = ref(keep())
const devices = ref(keep())
const saving = ref(false)
const valid = computed(
    () =>
        (speed.value.mode !== 'keep' || devices.value.mode !== 'keep') &&
        limitValid(speed.value, MBPS) &&
        limitValid(devices.value, 1),
)

watch(
    () => props.open,
    (open) => {
        if (!open) return
        speed.value = keep()
        devices.value = keep()
    },
)

async function submit() {
    if (!valid.value || saving.value) return
    saving.value = true
    try {
        const { changed } = await subscriptionApi.setLimits(
            props.users.map((u) => u.id),
            { speed_limit_bps: limitValue(speed.value, MBPS), device_limit: limitValue(devices.value, 1) },
        )
        pushToast('success', `已设置 ${changed} 个用户的限速和设备数`)
        emit('saved')
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        saving.value = false
    }
}
</script>

<template>
    <ModalShell :open="open" :title="`设置 ${users.length} 个用户的限速`" width="max-w-sm" @close="emit('close')">
        <form id="set-limits" class="flex flex-col gap-3.5" novalidate @submit.prevent="submit">
            <LimitField v-model="speed" label="限速" unit="Mbps" step="any" keepable />
            <LimitField v-model="devices" label="同时在线" unit="台" step="1" keepable />
        </form>

        <template #footer>
            <button class="btn btn-ghost btn-sm h-8 min-h-8 px-3 text-[12px] font-normal" @click="emit('close')">
                取消
            </button>
            <button
                type="submit"
                form="set-limits"
                class="btn btn-primary btn-sm h-8 min-h-8 px-3.5 text-[12px]"
                :disabled="!valid || saving">
                <span v-if="saving" class="loading loading-spinner loading-xs" />
                保存
            </button>
        </template>
    </ModalShell>
</template>
