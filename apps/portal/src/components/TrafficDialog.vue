<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import { errorText } from '@thorn/i18n/server'
import type { IdcInstanceView, PaymentProviderInfo } from '@thorn/api/models'
import { myIdcApi } from '@thorn/api/idc'
import { formatBytes, formatDay } from '@thorn/shared/utils/format'
import { formatPrice } from '@thorn/shared/utils/price'
import { diskText, trafficLimit } from '@thorn/shared/utils/server'
import { useToast } from '@thorn/ui/useToast'
import CheckoutFrame from './CheckoutFrame.vue'
import ProviderPicker from './ProviderPicker.vue'
import { usePayment } from '../usePayment'

/** 给一台云主机加本月流量 */
const props = defineProps<{ server: IdcInstanceView | null; providers: PaymentProviderInfo[] }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'ordered', paid: boolean): void }>()

const { t } = useI18n()
const { pushToast } = useToast()
const gb = ref<number>()
const submitting = ref(false)

const packs = computed(() => props.server?.packs ?? [])
watch(
    () => props.server?.id,
    () => (gb.value = packs.value[0]?.gb),
)
const total = computed(() => packs.value.find((p) => p.gb === gb.value)?.price_cents ?? 0)
const { provider, choices, selected, submitLabel, settle } = usePayment({
    providers: () => props.providers,
    currency: () => props.server?.currency,
    total: () => total.value,
})
const facts = computed(() => {
    const s = props.server
    if (!s) return []
    return [
        { label: t('portal.traffic.used'), value: formatBytes(s.traffic_used) },
        { label: t('portal.traffic.limit'), value: diskText(trafficLimit(s) ?? 0) },
        ...(s.traffic_reset_at ? [{ label: t('portal.traffic.until'), value: formatDay(s.traffic_reset_at) }] : []),
    ]
})

async function submit() {
    if (submitting.value || !selected.value || !gb.value) return
    submitting.value = true
    try {
        const order = await myIdcApi.buyTraffic(props.server!.id, gb.value, provider.value)
        if (settle(order, { paid: t('portal.server.done'), ordered: t('portal.traffic.ordered') })) return
        emit('ordered', order.status === 'paid')
    } catch (err) {
        pushToast('error', errorText(err))
    } finally {
        submitting.value = false
    }
}
</script>

<template>
    <CheckoutFrame
        :open="server !== null"
        :tag="t('portal.traffic')"
        :name="server?.name ?? ''"
        :facts="facts"
        :total="total"
        :full="total"
        :currency="server?.currency ?? ''"
        :can-submit="!submitting && Boolean(selected)"
        :submitting="submitting"
        :submit-label="submitLabel"
        @close="emit('close')"
        @submit="submit">
        <div>
            <span id="traffic-label" class="portal-label mb-2.5 block">{{ t('portal.traffic.choose') }}</span>
            <div role="radiogroup" aria-labelledby="traffic-label" class="grid grid-cols-2 gap-2 sm:grid-cols-3">
                <button
                    v-for="p in packs"
                    :key="p.gb"
                    type="button"
                    role="radio"
                    :aria-checked="p.gb === gb"
                    class="rounded-lg border px-4 py-3 text-left transition-colors"
                    :class="p.gb === gb ? 'border-primary bg-primary/8' : 'border-base-300 hover:border-base-content/30'"
                    @click="gb = p.gb">
                    <span class="num block text-[15px] font-semibold">{{ diskText(p.gb) }}</span>
                    <span class="num mt-0.5 block text-[13px] text-base-content/60">
                        {{ formatPrice(p.price_cents, server!.currency) }}
                    </span>
                </button>
            </div>
        </div>
        <ProviderPicker v-model="provider" :providers="choices" />
    </CheckoutFrame>
</template>
