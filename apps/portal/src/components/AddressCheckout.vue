<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import { errorText } from '@thorn/i18n/server'
import type { IdcAddOnQuoteView, IdcInstanceAddress, IdcInstanceView, PaymentProviderInfo } from '@thorn/api/models'
import { myIdcApi } from '@thorn/api/idc'
import { formatDay } from '@thorn/shared/utils/format'
import { formatPrice } from '@thorn/shared/utils/price'
import { useToast } from '@thorn/ui/useToast'
import CheckoutFrame from './CheckoutFrame.vue'
import ProviderPicker from './ProviderPicker.vue'
import { usePayment } from '../usePayment'

/** 加购一个 IP，或者把现有的换掉；价格由后端算 */
const props = defineProps<{
    server: IdcInstanceView | null
    /** 要换掉的那个，null 为加购 */
    address: IdcInstanceAddress | null
    providers: PaymentProviderInfo[]
}>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'ordered', paid: boolean): void }>()

const { t } = useI18n()
const { pushToast } = useToast()
const quote = ref<IdcAddOnQuoteView | null>(null)
const failure = ref('')
const submitting = ref(false)

let asking = 0
watch([() => props.server?.id, () => props.address?.id], async ([id, address]) => {
    const turn = ++asking
    quote.value = null
    failure.value = ''
    if (!id || address !== undefined) return
    try {
        const answer = await myIdcApi.quoteAddress(id)
        if (turn === asking) quote.value = answer
    } catch (err) {
        if (turn === asking) failure.value = errorText(err)
    }
})

/** null 为还没算出来 */
const cents = computed(() =>
    props.address ? (props.server?.address_offer?.replace_cents ?? null) : (quote.value?.amount_cents ?? null),
)
const total = computed(() => cents.value ?? 0)
const { provider, choices, selected, submitLabel, settle } = usePayment({
    providers: () => props.providers,
    currency: () => props.server?.currency,
    total: () => total.value,
})
const canSubmit = computed(
    () => !submitting.value && cents.value !== null && (total.value <= 0 || Boolean(selected.value)),
)

const facts = computed(() => {
    const { server, address } = props
    if (!server) return []
    if (address) return [{ label: t('portal.net.now'), value: address.address }]
    const price = (c: number | undefined) =>
        c === undefined ? '—' : `${formatPrice(c, server.currency)} / ${t('portal.term.month')}`
    return [
        { label: t('portal.net.price'), value: price(quote.value?.price_cents) },
        { label: t('portal.disk.monthly'), value: price(quote.value?.monthly_cents) },
        { label: t('portal.checkout.until'), value: server.expires_at ? formatDay(server.expires_at) : '' },
    ]
})

async function submit() {
    const { server, address } = props
    if (!canSubmit.value || !server) return
    submitting.value = true
    try {
        const order = address
            ? await myIdcApi.replaceAddress(server.id, address.id, provider.value)
            : await myIdcApi.buyAddress(server.id, provider.value)
        if (settle(order, { paid: t('portal.server.done'), ordered: t('portal.net.ordered') })) return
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
        :tag="t(address ? 'portal.net.changeTag' : 'portal.net.add')"
        :name="server?.name ?? ''"
        :facts="facts"
        :total="cents"
        :full="total"
        :currency="server?.currency ?? ''"
        :can-submit="canSubmit"
        :submitting="submitting"
        :submit-label="
            cents === null ? t('portal.checkout.submit') : address && !total ? t('portal.net.change') : submitLabel
        "
        @close="emit('close')"
        @submit="submit">
        <p class="text-[13.5px] leading-relaxed text-base-content/70">
            {{ t(address ? 'portal.net.changeHint' : 'portal.net.addHint') }}
        </p>
        <p v-if="failure" class="text-[14px] text-error">{{ failure }}</p>
        <ProviderPicker v-if="total > 0" v-model="provider" :providers="choices" />
    </CheckoutFrame>
</template>
