<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useToast } from '@thorn/ui/useToast'
import { useI18n } from '@thorn/i18n'
import { errorText } from '@thorn/i18n/server'
import type { IdcInstanceView, IdcSize, IdcUpgradeView, PaymentProviderInfo } from '@thorn/api/models'
import { myIdcApi } from '@thorn/api/idc'
import { formatPrice } from '@thorn/shared/utils/price'
import { formatDay } from '@thorn/shared/utils/format'
import { diskText, memoryText, sizeText } from '@thorn/shared/utils/server'
import CheckoutFrame from './CheckoutFrame.vue'
import ProviderPicker from './ProviderPicker.vue'
import { usePayment } from '../usePayment'

/** 换成更大的产品，补剩余时间的差价 */
const props = defineProps<{ server: IdcInstanceView | null; providers: PaymentProviderInfo[] }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'ordered', paid: boolean): void }>()

const { t } = useI18n()
const { pushToast } = useToast()

const options = ref<IdcUpgradeView[]>([])
const loading = ref(false)
const failure = ref('')
const productId = ref<number>()
const submitting = ref(false)

watch(
    () => props.server?.id,
    async (id) => {
        options.value = []
        productId.value = undefined
        failure.value = ''
        if (!id) return
        loading.value = true
        try {
            const list = await myIdcApi.upgrades(id)
            if (props.server?.id !== id) return
            options.value = list
            productId.value = list[0]?.product_id
        } catch (err) {
            if (props.server?.id === id) failure.value = errorText(err)
        } finally {
            if (props.server?.id === id) loading.value = false
        }
    },
    { immediate: true },
)

const chosen = computed(() => options.value.find((o) => o.product_id === productId.value))
const total = computed(() => chosen.value?.amount_cents ?? 0)
const { provider, choices, selected, submitLabel, settle } = usePayment({
    providers: () => props.providers,
    currency: () => props.server?.currency,
    total: () => total.value,
})
const canSubmit = computed(
    () => !submitting.value && Boolean(chosen.value) && (total.value <= 0 || Boolean(selected.value)),
)

/** 按小时计费的看每小时的价格 */
const priceOf = (o: IdcUpgradeView) =>
    o.hourly_cents === null
        ? `${formatPrice(o.price_cents, props.server!.currency)} / ${t('portal.term.month')}`
        : `${formatPrice(o.hourly_cents, props.server!.currency)} / ${t('portal.hourly.per')}`

/** 现在的 → 升级后的；没变的只写一个 */
const facts = computed(() => {
    const now = props.server
    if (!now) return []
    /** 数据盘和附加 IP 的月价不变 */
    const data = now.monthly_cents - now.price_cents
    const rate = (s: IdcSize) => (s.rate_mbps ? `${s.rate_mbps} Mbps` : t('common.unlimited'))
    const traffic = (s: IdcSize) => (s.traffic_gb ? diskText(s.traffic_gb) : t('common.unlimited'))
    const change = (label: string, text: (s: IdcSize & { price_cents: number }) => string) => {
        const [before, after] = [text(now), chosen.value ? text(chosen.value) : text(now)]
        return { label, value: before === after ? before : `${before} → ${after}` }
    }
    return [
        change(t('portal.server.cpu'), (s) => t('server.cores', { n: s.cores })),
        change(t('portal.server.memory'), (s) => memoryText(s.memory_mb)),
        change(t('portal.server.disk'), (s) => diskText(s.disk_gb)),
        change(t('portal.server.rate'), rate),
        change(t('portal.server.traffic'), traffic),
        now.hourly_cents === null
            ? change(t('portal.upgrade.monthly'), (s) => formatPrice(s.price_cents + data, now.currency))
            : { label: t('portal.server.price'), value: chosen.value ? priceOf(chosen.value) : '' },
        { label: t('portal.checkout.until'), value: now.expires_at ? formatDay(now.expires_at) : '' },
    ]
})

async function submit() {
    if (!canSubmit.value) return
    submitting.value = true
    try {
        const order = await myIdcApi.upgrade(props.server!.id, productId.value!, provider.value)
        if (settle(order, { paid: t('portal.server.done'), ordered: t('portal.upgrade.ordered') })) return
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
        :tag="t('portal.upgrade.tag')"
        :name="server?.name ?? ''"
        :facts="facts"
        :notice="chosen ? { warn: true, text: t('portal.upgrade.reboot') } : null"
        :total="total"
        :full="total"
        :currency="server?.currency ?? ''"
        :can-submit="canSubmit"
        :submitting="submitting"
        :submit-label="submitLabel"
        @close="emit('close')"
        @submit="submit">
        <div v-if="loading" class="flex flex-1 items-center justify-center py-16">
            <span class="loading loading-spinner text-base-content/50" />
        </div>
        <p v-else-if="failure || !options.length" class="flex-1 py-16 text-center text-[14px] text-base-content/60">
            {{ failure || t('portal.upgrade.none') }}
        </p>
        <template v-else>
            <div>
                <span id="upgrade-label" class="portal-label mb-2.5 block">{{ t('portal.upgrade.choose') }}</span>
                <div role="radiogroup" aria-labelledby="upgrade-label" class="flex flex-col gap-2">
                    <button
                        v-for="o in options"
                        :key="o.product_id"
                        type="button"
                        role="radio"
                        :aria-checked="o.product_id === productId"
                        class="flex items-center justify-between gap-4 rounded-lg border px-4 py-3 text-left transition-colors"
                        :class="
                            o.product_id === productId
                                ? 'border-primary bg-primary/8'
                                : 'border-base-300 hover:border-base-content/30'
                        "
                        @click="productId = o.product_id">
                        <span class="min-w-0">
                            <span class="block truncate text-[14.5px] font-medium">{{ o.name }}</span>
                            <span class="num mt-0.5 block text-[13px] text-base-content/60">{{ sizeText(o) }}</span>
                        </span>
                        <span class="num shrink-0 text-[14px] font-medium">{{ priceOf(o) }}</span>
                    </button>
                </div>
            </div>
            <ProviderPicker v-if="total > 0" v-model="provider" :providers="choices" />
        </template>
    </CheckoutFrame>
</template>
