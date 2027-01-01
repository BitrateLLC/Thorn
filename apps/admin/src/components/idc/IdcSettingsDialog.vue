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
    abuseMinutes: 60 as number | null,
    abuseCpu: null as number | null,
    abuseMbps: null as number | null,
    abuseSlow: false,
    abuseSlowCpu: 20 as number | null,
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
                abuseMinutes: s.abuse_minutes,
                abuseCpu: s.abuse_cpu_percent || null,
                abuseMbps: s.abuse_mbps || null,
                abuseSlow: s.abuse_slow,
                abuseSlowCpu: s.abuse_slow_cpu_percent,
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
            abuse_minutes: form.abuseMinutes ?? 60,
            abuse_cpu_percent: form.abuseCpu ?? 0,
            abuse_mbps: form.abuseMbps ?? 0,
            abuse_slow: form.abuseSlow,
            abuse_slow_cpu_percent: form.abuseSlowCpu ?? 20,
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
            <h3 class="mb-3 text-[13px] font-semibold">占用过高时提醒</h3>
            <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-3">
                <FormField label="CPU 平均超过" for="idc-abuse-cpu">
                    <NumberInput
                        id="idc-abuse-cpu"
                        v-model="form.abuseCpu"
                        optional
                        placeholder="不检测"
                        :min="1"
                        :max="100"
                        unit="%" />
                </FormField>
                <FormField label="上行平均超过" for="idc-abuse-mbps">
                    <NumberInput
                        id="idc-abuse-mbps"
                        v-model="form.abuseMbps"
                        optional
                        placeholder="不检测"
                        :min="1"
                        :max="1000000"
                        unit="Mbps" />
                </FormField>
                <FormField label="持续" for="idc-abuse-minutes" required>
                    <NumberInput id="idc-abuse-minutes" v-model="form.abuseMinutes" :min="5" :max="1440" unit="分钟" />
                </FormField>
            </div>
            <div class="mt-3 flex min-h-8 flex-wrap items-center gap-x-3 gap-y-2 text-[12.5px]">
                <label class="flex cursor-pointer items-center gap-2">
                    <Switch v-model="form.abuseSlow" size="xs" label="自动限速" />
                    自动限速，直到管理员解除
                </label>
                <template v-if="form.abuseSlow">
                    <span class="text-base-content/55">CPU 限到</span>
                    <NumberInput
                        v-model="form.abuseSlowCpu"
                        class="!w-24"
                        :min="1"
                        :max="100"
                        unit="%"
                        aria-label="CPU 限到" />
                </template>
            </div>
            <p v-if="form.abuseSlow" class="mt-1 text-[12px] text-base-content/50">带宽按「流量用完后限速」的数值限制</p>
        </section>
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
