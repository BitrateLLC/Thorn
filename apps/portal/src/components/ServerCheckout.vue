<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useToast } from '@thorn/ui/useToast'
import { useI18n } from '@thorn/i18n'
import { errorText, serverText } from '@thorn/i18n/server'
import type { IdcInstanceView, IdcStoreProduct, IdcStoreView, PaymentProviderInfo } from '@thorn/api/models'
import { myIdcApi } from '@thorn/api/idc'
import { addMonths, termPrice } from '@thorn/shared/utils/plan'
import { diskText, memoryText } from '@thorn/shared/utils/server'
import FormField from '@thorn/ui/FormField.vue'
import Select from '@thorn/ui/Select.vue'
import CheckoutFrame from './CheckoutFrame.vue'
import CouponField from './CouponField.vue'
import PriceLines from './PriceLines.vue'
import ProviderPicker from './ProviderPicker.vue'
import TermPicker from './TermPicker.vue'
import { useCoupon } from './useCoupon'

/** 买一台云主机，或者给已有的续费 */
const props = defineProps<{
    product: IdcStoreProduct | null
    server: IdcInstanceView | null
    images: IdcStoreView['images']
    providers: PaymentProviderInfo[]
}>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'ordered'): void }>()

const { t, locale } = useI18n()
const { pushToast } = useToast()

const target = computed(() => props.product ?? props.server)
const months = ref(1)
const provider = ref('')
const imageId = ref<number>()
const name = ref('')
const keys = ref('')
const submitting = ref(false)

const usable = computed(() => props.images.filter((i) => props.product?.image_ids.includes(i.id)))

watch(
    () => target.value?.id,
    () => {
        months.value = target.value?.billing.month_options[0] ?? 1
        imageId.value = usable.value[0]?.id
        name.value = ''
        keys.value = ''
    },
)

const price = computed(() => {
    const it = target.value
    return it ? termPrice(it.price_cents, it.billing, months.value) : { full: 0, off: 0, saved: 0, amount: 0 }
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
        { label: t('portal.server.disk'), value: diskText(it.disk_gb) },
        {
            label: t('portal.server.rate'),
            value: it.rate_mbps ? `${it.rate_mbps} Mbps` : t('common.unlimited'),
        },
        {
            label: t('portal.server.traffic'),
            value: it.traffic_gb ? diskText(it.traffic_gb) : t('common.unlimited'),
        },
        { label: t('portal.checkout.until'), value: day(addMonths(from, months.value)) },
    ]
})

const coupon = useCoupon({
    item: () => target.value?.id,
    months: () => months.value,
    quote: (code) =>
        myIdcApi.quoteCoupon(
            code,
            months.value,
            props.product ? { product_id: props.product.id } : { instance_id: props.server!.id },
        ),
})
const { applied, applying } = coupon
const total = computed(() => applied.value?.amount_cents ?? price.value.amount)

const selected = computed(() => props.providers.find((p) => p.code === provider.value))
/** 全额优惠后不用付款，也就不用选支付方式 */
const canSubmit = computed(
    () =>
        !submitting.value &&
        !applying.value &&
        (total.value <= 0 || Boolean(selected.value)) &&
        (!props.product || Boolean(imageId.value)),
)
const submitLabel = computed(() => {
    if (total.value <= 0) return t('portal.plan.getFree')
    return t(selected.value?.requires_redirect ? 'portal.checkout.pay' : 'portal.checkout.submit')
})

async function submit() {
    if (!canSubmit.value || coupon.pending()) return
    const paying = {
        months: months.value,
        payment_provider: provider.value,
        coupon_code: applied.value?.code,
    }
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
        if (order.checkout_url) {
            pushToast('info', t('portal.pay.redirecting'))
            window.location.assign(order.checkout_url)
            return
        }
        const done = props.product ? 'portal.server.ordered' : 'portal.server.renewOrdered'
        if (order.status === 'paid') pushToast('success', t('portal.server.done'))
        else pushToast('info', order.payment_instructions ? serverText(order.payment_instructions) : t(done))
        emit('ordered')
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
        :total="total"
        :full="price.full"
        :currency="target?.currency ?? ''"
        :can-submit="canSubmit"
        :submitting="submitting"
        :submit-label="submitLabel"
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

            <TermPicker
                :key="target.id"
                v-model="months"
                :billing="target.billing"
                :price-cents="target.price_cents"
                :currency="target.currency" />
            <ProviderPicker v-if="total > 0" v-model="provider" :providers="providers" />
            <CouponField :coupon="coupon" :submitting="submitting" />
            <PriceLines
                :label="t('portal.server.price')"
                :price="price"
                :unit-cents="target.price_cents"
                :months="months"
                :currency="target.currency"
                :coupon="applied" />
        </template>
    </CheckoutFrame>
</template>
