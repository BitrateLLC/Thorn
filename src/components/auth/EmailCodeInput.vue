<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue'
import { useToast } from '../../composables/useToast'
import { useI18n } from '../../i18n'
import { errorText, serverText } from '../../i18n/server'
import type { EmailCodeSentView } from '../../shared/api/models'

/** 邮箱验证码输入框，右侧带「获取验证码」按钮和重发倒计时。 */
const props = defineProps<{
    id: string
    modelValue: string
    /** 发送验证码；校验不通过时返回 null 表示不发送 */
    send: () => Promise<EmailCodeSentView> | null
    invalid?: boolean
}>()
const emit = defineEmits<{ (e: 'update:modelValue', value: string): void }>()

const { pushToast } = useToast()
const { t } = useI18n()

const sending = ref(false)
const countdown = ref(0)
let timer: number | undefined

function startCountdown(seconds: number) {
    countdown.value = seconds
    window.clearInterval(timer)
    timer = window.setInterval(() => {
        countdown.value -= 1
        if (countdown.value <= 0) window.clearInterval(timer)
    }, 1000)
}

async function request() {
    if (sending.value || countdown.value > 0) return
    const pending = props.send()
    if (!pending) return
    sending.value = true
    try {
        const res = await pending
        pushToast('success', serverText(res.message))
        startCountdown(res.cooldown)
    } catch (err) {
        const text = errorText(err)
        pushToast('error', text)
        // 「请 N 秒后再试」时同步倒计时
        const wait = /(\d+)\s*(秒|s)/.exec(text)
        if (wait) startCountdown(Number(wait[1]))
    } finally {
        sending.value = false
    }
}

onBeforeUnmount(() => window.clearInterval(timer))
</script>

<template>
    <div class="flex gap-2">
        <input
            :id="id"
            :value="modelValue"
            type="text"
            inputmode="numeric"
            autocomplete="one-time-code"
            maxlength="6"
            class="input auth-input num min-w-0 flex-1 tracking-[0.3em]"
            :class="invalid && 'border-error/70'"
            :placeholder="t('auth.code.ph')"
            @input="emit('update:modelValue', ($event.target as HTMLInputElement).value.replace(/\D/g, ''))" />
        <button
            type="button"
            class="btn auth-input h-auto min-h-0 shrink-0 border-base-300 bg-base-100 px-3.5 font-normal shadow-none"
            :disabled="sending || countdown > 0"
            @click="request">
            <span v-if="sending" class="loading loading-spinner loading-xs" />
            <template v-else-if="countdown > 0">{{ t('auth.code.resend', { n: countdown }) }}</template>
            <template v-else>{{ t('auth.code.send') }}</template>
        </button>
    </div>
</template>
