<script setup lang="ts">
import { useI18n } from '@thorn/i18n'
import type { CouponQuoteView } from '@thorn/api/models'
import { discountText } from '@thorn/shared/utils/plan'
import { formatPrice } from '@thorn/shared/utils/price'

/** 价格怎么算出来的：原价、长期折扣、优惠码 */
defineProps<{
    label: string
    price: { full: number; off: number; saved: number }
    unitCents: number
    /** 按月付费时买几个月 */
    months: number | null
    currency: string
    /** 用上的优惠码 */
    coupon?: CouponQuoteView | null
}>()

const { t, tn } = useI18n()
</script>

<template>
    <dl class="mt-auto flex flex-col gap-2.5 border-t border-base-300/70 pt-5 text-[14px]">
        <div class="flex items-baseline justify-between gap-4">
            <dt class="text-base-content/60">
                {{ label }}
                <span v-if="months" class="num ml-1 text-[13px] text-base-content/45">
                    {{ formatPrice(unitCents, currency) }} × {{ months }}
                </span>
            </dt>
            <dd class="num font-medium">{{ formatPrice(price.full, currency) }}</dd>
        </div>
        <div v-if="months && price.saved > 0" class="flex items-baseline justify-between gap-4 text-success">
            <dt>{{ t('portal.checkout.termOff', { term: tn('portal.term.months', months), off: discountText(price.off) }) }}</dt>
            <dd class="num shrink-0 font-medium">−{{ formatPrice(price.saved, currency) }}</dd>
        </div>
        <div v-if="coupon" class="flex items-baseline justify-between gap-4 text-success">
            <dt class="min-w-0 truncate">
                {{ t('portal.checkout.discount') }}
                <span class="num ml-1 rounded bg-success/12 px-1.5 py-0.5 text-[12px]">{{ coupon.code }}</span>
                <span v-if="coupon.only_months" class="ml-1.5 text-[13px]">
                    {{ tn('portal.checkout.onlyMonths', coupon.only_months) }}
                </span>
            </dt>
            <dd class="num shrink-0 font-medium">
                −{{ formatPrice(coupon.discount_cents, currency) }}
            </dd>
        </div>
    </dl>
</template>
