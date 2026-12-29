<script setup lang="ts">
import { reactive, ref, watch } from 'vue'
import { useToast } from '@thorn/ui/useToast'
import type { IdcSettings } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import FormField from '@thorn/ui/FormField.vue'
import NumberInput from '@thorn/ui/NumberInput.vue'
import Switch from '@thorn/ui/Switch.vue'
import IdcDialog from './IdcDialog.vue'

const props = defineProps<{ open: boolean; busy: boolean }>()
const emit = defineEmits<{
    (e: 'close'): void
    (e: 'submit', req: IdcSettings, rdns: { url: string; key: string }): void
}>()

const { pushToast } = useToast()
const form = reactive({
    deleteAfter: null as number | null,
    throttle: 1 as number | null,
    cancelAfter: 24 as number | null,
    ipRest: 24 as number | null,
    blockSmtp: true,
    rdnsUrl: '',
    rdnsKey: '',
})
const keySet = ref(false)

watch(
    () => props.open,
    async (open) => {
        if (!open) return
        try {
            const [s, rdns] = await Promise.all([idcApi.settings(), idcApi.rdns()])
            Object.assign(form, {
                deleteAfter: s.delete_after_days || null,
                throttle: s.throttle_mbps,
                cancelAfter: s.cancel_after_hours || null,
                ipRest: s.ip_rest_hours,
                blockSmtp: s.block_smtp,
                rdnsUrl: rdns.url,
                rdnsKey: '',
            })
            keySet.value = rdns.key_set
        } catch (err) {
            pushToast('error', err instanceof Error ? err.message : String(err))
            emit('close')
        }
    },
)

function submit() {
    emit(
        'submit',
        {
            delete_after_days: form.deleteAfter ?? 0,
            throttle_mbps: form.throttle ?? 1,
            cancel_after_hours: form.cancelAfter ?? 0,
            ip_rest_hours: form.ipRest ?? 0,
            block_smtp: form.blockSmtp,
        },
        { url: form.rdnsUrl.trim(), key: form.rdnsKey.trim() },
    )
}
</script>

<template>
    <IdcDialog :open="open" title="云主机设置" width="max-w-lg" :busy="busy" @close="emit('close')" @submit="submit">
        <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
            <FormField label="到期后自动删除" for="idc-delete-after">
                <NumberInput
                    id="idc-delete-after"
                    v-model="form.deleteAfter"
                    optional
                    placeholder="不自动删除"
                    :max="3650"
                    unit="天后" />
            </FormField>
            <FormField label="没付款的订单自动取消" for="idc-cancel-after">
                <NumberInput
                    id="idc-cancel-after"
                    v-model="form.cancelAfter"
                    optional
                    placeholder="不自动取消"
                    :max="8760"
                    unit="小时后" />
            </FormField>
            <FormField label="流量用完后限速" for="idc-throttle" required>
                <NumberInput id="idc-throttle" v-model="form.throttle" :min="1" :max="100000" unit="Mbps" />
            </FormField>
            <FormField label="收回的 IP 再次分配" for="idc-ip-rest" required>
                <NumberInput id="idc-ip-rest" v-model="form.ipRest" :max="8760" unit="小时后" />
            </FormField>
        </div>
        <label class="flex w-fit cursor-pointer items-center gap-2 text-[12.5px]">
            <Switch v-model="form.blockSmtp" size="xs" label="拦截对外的 25 端口" />
            拦截对外的 25 端口（防止发垃圾邮件）
        </label>
        <section class="border-t border-base-300/60 pt-4">
            <h3 class="mb-3 text-[13px] font-semibold">反向解析（PowerDNS）</h3>
            <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                <FormField label="API 地址" for="rdns-url">
                    <input
                        id="rdns-url"
                        v-model="form.rdnsUrl"
                        class="input input-sm num w-full"
                        placeholder="http://10.0.0.5:8081" />
                </FormField>
                <FormField label="API 密钥" for="rdns-key">
                    <input
                        id="rdns-key"
                        v-model="form.rdnsKey"
                        type="password"
                        class="input input-sm num w-full"
                        autocomplete="new-password"
                        :placeholder="keySet ? '已设置，留空不改' : ''" />
                </FormField>
            </div>
        </section>
    </IdcDialog>
</template>
