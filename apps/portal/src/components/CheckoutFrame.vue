<script setup lang="ts">
import { useI18n } from '@thorn/i18n'
import { formatPrice } from '@thorn/shared/utils/price'
import ModalShell from '@thorn/ui/ModalShell.vue'

/** 确认订单的弹窗：左边是买到什么，右边（默认插槽）选怎么付，底部是应付金额 */
const props = defineProps<{
    open: boolean
    /** 新购、续费…… */
    tag: string
    name: string
    description?: string
    facts: { label: string; value: string }[]
    notice?: { warn: boolean; text: string } | null
    /** null 为还没算出来 */
    total: number | null
    /** 优惠前的价格 */
    full: number
    currency: string
    canSubmit: boolean
    submitting: boolean
    submitLabel: string
}>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'submit'): void }>()

const { t } = useI18n()

function close() {
    if (!props.submitting) emit('close')
}
</script>

<template>
    <ModalShell :open="open" :title="t('portal.checkout.title')" width="max-w-3xl" body-class="" @close="close">
        <div class="grid grid-cols-1 md:grid-cols-[18rem_minmax(0,1fr)]">
            <!-- 买到什么 -->
            <section class="border-b border-base-300/70 bg-base-200/60 px-6 py-6 md:border-r md:border-b-0">
                <span class="rounded-full bg-primary/12 px-2.5 py-1 text-[12px] leading-none font-medium text-primary">
                    {{ tag }}
                </span>
                <h3 class="mt-3.5 text-[22px] leading-tight font-semibold tracking-tight break-words">{{ name }}</h3>
                <p v-if="description" class="mt-1.5 line-clamp-3 text-[13px] leading-relaxed text-base-content/55">
                    {{ description }}
                </p>
                <dl class="mt-5 flex flex-col gap-3 border-t border-base-300/70 pt-5 text-[13.5px]">
                    <div v-for="f in facts" :key="f.label" class="flex items-baseline justify-between gap-4">
                        <dt class="shrink-0 text-base-content/55">{{ f.label }}</dt>
                        <dd class="num text-right font-medium">{{ f.value }}</dd>
                    </div>
                </dl>
                <p
                    v-if="notice"
                    class="mt-5 rounded-lg px-3 py-2.5 text-[12.5px] leading-relaxed"
                    :class="notice.warn ? 'bg-warning/10 text-warning' : 'bg-success/10 text-success'">
                    {{ notice.text }}
                </p>
            </section>

            <!-- 怎么付 -->
            <div class="flex min-w-0 flex-col gap-6 px-6 py-6"><slot /></div>
        </div>

        <template #footer>
            <div class="mr-auto flex min-w-0 flex-wrap items-baseline gap-x-2.5 py-1 pl-2" aria-live="polite">
                <span class="text-[13.5px] text-base-content/60">{{ t('portal.checkout.total') }}</span>
                <span class="num text-[24px] leading-tight font-semibold tracking-tight">
                    {{ total === null ? '—' : formatPrice(total, currency) }}
                </span>
                <span v-if="total !== null && total < full" class="num text-[13.5px] text-base-content/45 line-through">
                    {{ formatPrice(full, currency) }}
                </span>
            </div>
            <button
                type="button"
                class="portal-btn-primary mr-2 shrink-0 !shadow-none sm:min-w-40"
                :disabled="!canSubmit"
                @click="emit('submit')">
                <span v-if="submitting" class="loading loading-spinner loading-xs" />
                {{ submitLabel }}
            </button>
        </template>
    </ModalShell>
</template>
