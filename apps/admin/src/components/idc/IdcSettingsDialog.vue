<script setup lang="ts">
import { ref, watch } from 'vue'
import { useToast } from '@thorn/ui/useToast'
import type { IdcSettings } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import FormField from '@thorn/ui/FormField.vue'
import NumberInput from '@thorn/ui/NumberInput.vue'
import IdcDialog from './IdcDialog.vue'

const props = defineProps<{ open: boolean; busy: boolean }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'submit', req: IdcSettings): void }>()

const { pushToast } = useToast()
const deleteAfter = ref<number | null>(null)
const throttle = ref<number | null>(1)

watch(
    () => props.open,
    async (open) => {
        if (!open) return
        try {
            const s = await idcApi.settings()
            deleteAfter.value = s.delete_after_days || null
            throttle.value = s.throttle_mbps
        } catch (err) {
            pushToast('error', err instanceof Error ? err.message : String(err))
            emit('close')
        }
    },
)
</script>

<template>
    <IdcDialog
        :open="open"
        title="云主机设置"
        width="max-w-sm"
        :busy="busy"
        @close="emit('close')"
        @submit="emit('submit', { delete_after_days: deleteAfter ?? 0, throttle_mbps: throttle ?? 1 })">
        <FormField label="到期多少天后自动删除" for="idc-delete-after">
            <NumberInput id="idc-delete-after" v-model="deleteAfter" optional placeholder="不自动删除" :max="3650" unit="天" />
        </FormField>
        <FormField label="流量用完后限速" for="idc-throttle" required>
            <NumberInput id="idc-throttle" v-model="throttle" :min="1" :max="100000" unit="Mbps" />
        </FormField>
    </IdcDialog>
</template>
