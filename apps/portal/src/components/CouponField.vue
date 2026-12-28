<script setup lang="ts">
import { useI18n } from '@thorn/i18n'
import type { Coupon } from './useCoupon'

/** 优惠码输入框 */
const props = defineProps<{ coupon: Coupon; submitting: boolean }>()

const { t } = useI18n()
const { input, error, applying, quote, applied, message, apply, clear } = props.coupon
</script>

<template>
    <form @submit.prevent="apply">
        <label class="portal-label mb-2.5 block" for="checkout-coupon">{{ t('portal.coupon.label') }}</label>
        <div class="flex gap-2">
            <input
                id="checkout-coupon"
                v-model="input"
                type="text"
                maxlength="32"
                autocomplete="off"
                class="input auth-input num !h-10 min-w-0 flex-1 uppercase placeholder:normal-case"
                :class="message ? 'border-error/70' : applied && 'border-success/60'"
                :placeholder="t('portal.coupon.placeholder')"
                :readonly="quote !== null"
                @input="error = ''" />
            <button v-if="quote" type="button" class="portal-btn-outline h-10 min-w-20" :disabled="submitting" @click="clear">
                {{ t('portal.coupon.clear') }}
            </button>
            <button
                v-else
                type="submit"
                class="portal-btn-outline h-10 min-w-20 disabled:opacity-45"
                :disabled="applying || !input.trim()">
                <span v-if="applying" class="loading loading-spinner loading-xs" />
                <template v-else>{{ t('portal.coupon.apply') }}</template>
            </button>
        </div>
        <p v-if="message" class="mt-1.5 text-[13px] text-error" role="alert">{{ message }}</p>
    </form>
</template>
