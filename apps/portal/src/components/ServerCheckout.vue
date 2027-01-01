<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useToast } from '@thorn/ui/useToast'
import { useI18n } from '@thorn/i18n'
import { errorText } from '@thorn/i18n/server'
import type { IdcInstanceView, IdcStoreProduct, IdcStoreView, PaymentProviderInfo } from '@thorn/api/models'
import { myIdcApi } from '@thorn/api/idc'
import { formatPrice } from '@thorn/shared/utils/price'
import { addMonths, termPrice } from '@thorn/shared/utils/plan'
import { diskText, memoryText } from '@thorn/shared/utils/server'
import FormField from '@thorn/ui/FormField.vue'
import Segmented from '@thorn/ui/Segmented.vue'
import Select from '@thorn/ui/Select.vue'
import CheckoutFrame from './CheckoutFrame.vue'
import DiscountField from './DiscountField.vue'
import PriceLines from './PriceLines.vue'
import ProviderPicker from './ProviderPicker.vue'
import TermPicker from './TermPicker.vue'
import { useDiscount } from './useDiscount'
import { balance, usePayment } from '../usePayment'

/** 买一台云主机，或者给已有的续费 */
const props = defineProps<{
    product: IdcStoreProduct | null
    server: IdcInstanceView | null
    images: IdcStoreView['images']
    providers: PaymentProviderInfo[]
}>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'ordered', paid: boolean): void }>()

const { t, locale } = useI18n()
const { pushToast } = useToast()

const target = computed(() => props.product ?? props.server)
/** 月价；续费连同数据盘 */
const unit = computed(() => props.product?.price_cents ?? props.server?.monthly_cents ?? 0)
const months = ref(1)
const HOURS_AHEAD = 24
/** 按小时买：没有期限，从余额先付一天 */
const term = ref<'monthly' | 'hourly'>('monthly')
const hourly = computed(() => (term.value === 'hourly' ? (props.product?.hourly_cents ?? null) : null))
const imageId = ref<number>()
const name = ref('')
const keys = ref('')
const submitting = ref(false)

const usable = computed(() => props.images.filter((i) => props.product?.image_ids.includes(i.id)))

watch(
    () => target.value?.id,
    () => {
        months.value = target.value?.billing.month_options[0] ?? 1
        term.value = 'monthly'
        imageId.value = usable.value[0]?.id
        name.value = ''
        keys.value = ''
    },
)

const price = computed(() => {
    const it = target.value
    return it ? termPrice(unit.value, it.billing, months.value) : { full: 0, off: 0, saved: 0, amount: 0 }
})
const day = (at: Date) =>
    at.toLocaleDateString(locale.value === 'zh' ? 'zh-CN' : 'en-US', {
        year: 'numeric',
        month: locale.value === 'zh' ? 'long' : 'short',
        day: 'numeric',
    })

const facts = computed(() => {
    const it = target.value
    if (!it) return []
    const from = new Date(Math.max(Date.now(), (props.server?.expires_at ?? 0) * 1000))
    return [
        { label: t('portal.server.region'), value: it.region },
        { label: t('portal.server.cpu'), value: t('server.cores', { n: it.cores }) },
        { label: t('portal.server.memory'), value: memoryText(it.memory_mb) },
        {
            label: t('portal.server.disk'),
            value: [it.disk_gb, ...(props.server?.disks ?? []).filter((d) => !d.deleting).map((d) => d.gb)]
                .map(diskText)
                .join(' + '),
        },
        {
            label: t('portal.server.rate'),
            value: it.rate_mbps ? `${it.rate_mbps} Mbps` : t('common.unlimited'),
        },
        {
            label: t('portal.server.traffic'),
            value: it.traffic_gb ? diskText(it.traffic_gb) : t('common.unlimited'),
        },
        hourly.value === null
            ? { label: t('portal.checkout.until'), value: day(addMonths(from, months.value)) }
            : {
                  label: t('portal.server.price'),
                  value: `${formatPrice(hourly.value, it.currency)} / ${t('portal.hourly.per')}`,
              },
    ]
})

const card = useDiscount({
    item: () => target.value?.id,
    shop: 'servers',
    offer: () => props.product?.id,
    months: () => months.value,
    quote: (chosen) =>
        myIdcApi.quoteGift(
            chosen,
            months.value,
            props.product ? { product_id: props.product.id } : { instance_id: props.server!.id },
        ),
})
const { applied, applying, choice } = card
const total = computed(() =>
    hourly.value === null ? (applied.value?.amount_cents ?? price.value.amount) : hourly.value * HOURS_AHEAD,
)
/** 余额不够先付一天 */
const short = computed(() => {
    if (hourly.value === null) return false
    const mine = balance.value.balances.find((b) => b.currency === target.value?.currency)
    return (mine?.cents ?? 0) < total.value
})
const notice = computed(() => {
    if (hourly.value !== null)
        return { warn: short.value, text: t(short.value ? 'portal.hourly.short' : 'portal.hourly.hint') }
    return props.server?.hourly_cents != null ? { warn: false, text: t('portal.hourly.convertHint') } : null
})

const { provider, choices, selected, submitLabel, settle } = usePayment({
    providers: () => props.providers,
    currency: () => target.value?.currency,
    total: () => total.value,
})
/** 全额优惠后不用付款，也就不用选支付方式 */
const canSubmit = computed(
    () =>
        !submitting.value &&
        !applying.value &&
        (hourly.value === null ? total.value <= 0 || Boolean(selected.value) : !short.value) &&
        (!props.product || Boolean(imageId.value)),
)
async function submit() {
    if (!canSubmit.value || card.pending()) return
    const paying =
        hourly.value === null
            ? { months: months.value, payment_provider: provider.value, ...choice.value }
            : { months: 0, hourly: true, payment_provider: 'balance' }
    submitting.value = true
    try {
        const order = props.product
            ? await myIdcApi.buy({
                  product_id: props.product.id,
                  image_id: imageId.value!,
                  name: name.value.trim(),
                  ssh_keys: keys.value.split('\n').filter((k) => k.trim()),
                  ...paying,
              })
            : await myIdcApi.renew(props.server!.id, paying)
        const ordered = t(props.product ? 'portal.server.ordered' : 'portal.server.renewOrdered')
        if (settle(order, { paid: t('portal.server.done'), ordered })) return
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
        :open="target !== null"
        :tag="t(product ? 'portal.checkout.new' : 'portal.checkout.renew')"
        :name="target?.name ?? ''"
        :description="product?.description"
        :facts="facts"
        :notice="notice"
        :total="total"
        :full="hourly === null ? price.full : total"
        :currency="target?.currency ?? ''"
        :can-submit="canSubmit"
        :submitting="submitting"
        :submit-label="hourly === null ? submitLabel : t('portal.checkout.pay')"
        @close="emit('close')"
        @submit="submit">
        <template v-if="target">
            <div v-if="product" class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <FormField size="md" :label="t('server.image')">
                    <Select
                        v-model="imageId"
                        size="md"
                        class="w-full"
                        :placeholder="t('server.imageNone')"
                        :options="usable.map((i) => ({ value: i.id, label: i.name }))" />
                </FormField>
                <FormField size="md" :label="t('portal.server.name')" for="buy-name">
                    <input
                        id="buy-name"
                        v-model="name"
                        class="input h-9 w-full text-[13.5px]"
                        maxlength="60"
                        autocomplete="off"
                        :placeholder="t('portal.server.namePh')" />
                </FormField>
                <FormField size="md" :label="t('server.sshKeys')" for="buy-keys" class="sm:col-span-2">
                    <textarea
                        id="buy-keys"
                        v-model="keys"
                        class="textarea num min-h-0 w-full text-[12.5px]"
                        rows="2"
                        spellcheck="false"
                        :placeholder="t('server.sshKeysPh')" />
                </FormField>
            </div>

            <div v-if="product && product.hourly_cents !== null">
                <span class="portal-label mb-2.5 block">{{ t('portal.hourly.term') }}</span>
                <Segmented
                    v-model="term"
                    size="md"
                    block
                    :label="t('portal.hourly.term')"
                    :options="[
                        { value: 'monthly', label: t('portal.hourly.monthly') },
                        { value: 'hourly', label: t('portal.hourly') },
                    ]" />
            </div>
            <template v-if="hourly === null">
                <TermPicker
                    :key="target.id"
                    v-model="months"
                    :billing="target.billing"
                    :price-cents="unit"
                    :currency="target.currency" />
                <ProviderPicker v-if="total > 0" v-model="provider" :providers="choices" />
                <DiscountField :card="card" :currency="target.currency" :submitting="submitting" />
                <PriceLines
                    :label="t('portal.server.price')"
                    :price="price"
                    :unit-cents="unit"
                    :months="months"
                    :currency="target.currency"
                    :card="applied" />
            </template>
            <dl v-else class="flex items-baseline justify-between border-t border-base-300/70 pt-4 text-[13.5px]">
                <dt class="text-base-content/60">{{ t('portal.hourly.prepay') }}</dt>
                <dd class="num font-medium">{{ formatPrice(total, target.currency) }}</dd>
            </dl>
        </template>
    </CheckoutFrame>
</template>
