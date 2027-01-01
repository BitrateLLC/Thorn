<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import { errorText } from '@thorn/i18n/server'
import type { IdcAddOnQuoteView, IdcInstanceDisk, IdcInstanceView, PaymentProviderInfo } from '@thorn/api/models'
import { myIdcApi } from '@thorn/api/idc'
import { formatDay } from '@thorn/shared/utils/format'
import { formatPrice } from '@thorn/shared/utils/price'
import { diskText } from '@thorn/shared/utils/server'
import { useToast } from '@thorn/ui/useToast'
import FormField from '@thorn/ui/FormField.vue'
import NumberInput from '@thorn/ui/NumberInput.vue'
import CheckoutFrame from './CheckoutFrame.vue'
import ProviderPicker from './ProviderPicker.vue'
import { usePayment } from '../usePayment'

/** 买一块数据盘，或者给已有的扩容；补到期前的差价，金额由后端算 */
const props = defineProps<{
    server: IdcInstanceView | null
    /** null 为新的一块 */
    disk: IdcInstanceDisk | null
    providers: PaymentProviderInfo[]
}>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'ordered', paid: boolean): void }>()

const { t } = useI18n()
const { pushToast } = useToast()
const gb = ref<number | null>(null)
const quote = ref<IdcAddOnQuoteView | null>(null)
const failure = ref('')
const submitting = ref(false)

const offer = computed(() => props.server?.disk_offer ?? null)
const least = computed(() => (props.disk?.gb ?? 0) + (offer.value?.step_gb ?? 0))
const fits = computed(() => {
    const { value: size } = gb
    if (!offer.value || size === null) return false
    return size >= least.value && size <= offer.value.max_gb && (size - least.value) % offer.value.step_gb === 0
})
const rule = computed(() =>
    offer.value ? t('portal.disk.rule', { step: diskText(offer.value.step_gb), max: diskText(offer.value.max_gb) }) : '',
)

// 列表随时会刷新，只在换了一台或一块时才重填
watch(
    [() => props.server?.id, () => props.disk?.id],
    () => (gb.value = props.server ? least.value : null),
)

/** 停下来再问价；晚到的旧价格不要 */
let asking = 0
let timer: ReturnType<typeof setTimeout> | undefined
watch([() => props.server?.id, () => props.disk?.id, gb], ([id, disk, size]) => {
    const turn = ++asking
    clearTimeout(timer)
    quote.value = null
    failure.value = ''
    if (!id || !fits.value) return
    timer = setTimeout(async () => {
        try {
            const answer = await myIdcApi.quoteDisk(id, { disk, gb: size! })
            if (turn === asking) quote.value = answer
        } catch (err) {
            if (turn === asking) failure.value = errorText(err)
        }
    }, 250)
})

const total = computed(() => quote.value?.amount_cents ?? 0)
const { provider, choices, selected, submitLabel, settle } = usePayment({
    providers: () => props.providers,
    currency: () => props.server?.currency,
    total: () => total.value,
})
const canSubmit = computed(
    () => !submitting.value && quote.value !== null && (total.value <= 0 || Boolean(selected.value)),
)

const facts = computed(() => {
    const { server, disk } = props
    if (!server) return []
    const size = fits.value ? diskText(gb.value!) : '—'
    const price = (cents: number | undefined) =>
        cents === undefined ? '—' : `${formatPrice(cents, server.currency)} / ${t('portal.term.month')}`
    return [
        { label: t('server.disk'), value: disk ? `${diskText(disk.gb)} → ${size}` : size },
        { label: t('portal.disk.price'), value: price(quote.value?.price_cents) },
        { label: t('portal.disk.monthly'), value: price(quote.value?.monthly_cents) },
        { label: t('portal.checkout.until'), value: server.expires_at ? formatDay(server.expires_at) : '' },
    ]
})

async function submit() {
    if (!canSubmit.value) return
    submitting.value = true
    try {
        const order = await myIdcApi.buyDisk(props.server!.id, {
            disk: props.disk?.id,
            gb: gb.value!,
            payment_provider: provider.value,
        })
        if (settle(order, { paid: t('portal.server.done'), ordered: t('portal.disk.ordered') })) return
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
        :tag="t(disk ? 'portal.disk.grow' : 'portal.disk.add')"
        :name="server?.name ?? ''"
        :facts="facts"
        :notice="{ warn: true, text: t(disk ? 'portal.disk.growHint' : 'portal.disk.newHint') }"
        :total="quote && total"
        :full="total"
        :currency="server?.currency ?? ''"
        :can-submit="canSubmit"
        :submitting="submitting"
        :submit-label="quote ? submitLabel : t('portal.checkout.submit')"
        @close="emit('close')"
        @submit="submit">
        <FormField
            size="md"
            :label="t(disk ? 'portal.disk.growTo' : 'portal.disk.size')"
            for="disk-size"
            :hint="rule"
            :error="failure || (fits ? undefined : rule)">
            <NumberInput
                id="disk-size"
                v-model="gb"
                class="!h-10 text-[14px]"
                :min="least"
                :max="offer?.max_gb"
                :step="offer?.step_gb"
                unit="GB" />
        </FormField>
        <ProviderPicker v-if="total > 0" v-model="provider" :providers="choices" />
    </CheckoutFrame>
</template>
