<script setup lang="ts">
import { useI18n } from '@thorn/i18n'
import { discountName } from '../gifts'
import type { DiscountCard } from './useDiscount'

/** 用打折卡：点账户里的，或者输入卡密 */
const props = defineProps<{ card: DiscountCard; currency: string; submitting: boolean }>()

const { t } = useI18n()
const { input, cardId, held, error, applying, quote, applied, message, apply, clear, pick } = props.card
</script>

<template>
    <form @submit.prevent="apply">
        <label class="portal-label mb-2.5 block" for="checkout-card">{{ t('portal.gift.kind.discount') }}</label>
        <div v-if="held.length" class="mb-2.5 flex flex-wrap gap-2">
            <button
                v-for="c in held"
                :key="c.id"
                type="button"
                class="min-h-10 rounded-lg border px-3 py-1.5 text-left text-[14px] transition-colors disabled:opacity-45"
                :class="
                    cardId === c.id ? 'border-primary bg-primary/[0.07]' : 'border-base-300 hover:border-base-content/25'
                "
                :aria-pressed="cardId === c.id"
                :disabled="applying || submitting"
                @click="pick(c.id)">
                <span class="font-medium">{{ discountName(c.effect, currency) }}</span>
                <span class="num ml-2 text-[12.5px] text-base-content/50">{{ c.label }}</span>
            </button>
        </div>
        <div v-if="cardId === undefined" class="flex gap-2">
            <input
                id="checkout-card"
                v-model="input"
                type="text"
                maxlength="32"
                autocomplete="off"
                class="input auth-input num !h-10 min-w-0 flex-1 uppercase placeholder:normal-case"
                :class="message ? 'border-error/70' : applied && 'border-success/60'"
                :placeholder="t('portal.gift.placeholder')"
                :readonly="quote !== null"
                @input="error = ''" />
            <button v-if="quote" type="button" class="portal-btn-outline h-10 min-w-20" :disabled="submitting" @click="clear">
                {{ t('portal.discount.clear') }}
            </button>
            <button
                v-else
                type="submit"
                class="portal-btn-outline h-10 min-w-20 disabled:opacity-45"
                :disabled="applying || !input.trim()">
                <span v-if="applying" class="loading loading-spinner loading-xs" />
                <template v-else>{{ t('portal.discount.apply') }}</template>
            </button>
        </div>
        <p v-if="message" class="mt-1.5 text-[13px] text-error" role="alert">{{ message }}</p>
    </form>
</template>
