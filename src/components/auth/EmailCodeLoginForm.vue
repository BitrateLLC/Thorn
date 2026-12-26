<script setup lang="ts">
import { computed, ref } from 'vue'
import { useToast } from '../../composables/useToast'
import type { Signin } from '../../composables/useSignin'
import { useI18n } from '../../i18n'
import { errorText } from '../../i18n/server'
import { signinApi } from '../../shared/api/modules/signin'
import FormField from '../ui/FormField.vue'
import EmailCodeInput from './EmailCodeInput.vue'
import TurnstileWidget from './TurnstileWidget.vue'

/** 不用密码，用发到账户邮箱的验证码登录 */
const props = defineProps<{ signin: Signin }>()
const emit = defineEmits<{ (e: 'back'): void }>()

const { pushToast } = useToast()
const { t } = useI18n()

const account = ref('')
const code = ref('')
const attempted = ref(false)
const accountError = computed(() => (account.value.trim() ? '' : t('auth.err.account')))
const codeError = computed(() => (/^\d{6}$/.test(code.value) ? '' : t('auth.err.code')))
const show = (msg: string) => (attempted.value ? msg : '')

function send() {
    if (accountError.value) {
        pushToast('error', accountError.value)
        return null
    }
    return signinApi.sendEmailLoginCode(account.value.trim())
}

async function submit() {
    attempted.value = true
    if (accountError.value || codeError.value) return
    try {
        await props.signin.emailCode(account.value.trim(), code.value)
    } catch (err) {
        pushToast('error', errorText(err))
    }
}
</script>

<template>
    <form class="mt-6 flex flex-col gap-4" novalidate @submit.prevent="submit">
        <FormField size="md" :label="t('signin.email.account')" for="email-login-account" :error="show(accountError)">
            <input
                id="email-login-account"
                v-model="account"
                type="text"
                autocomplete="username"
                autocapitalize="off"
                spellcheck="false"
                class="input auth-input w-full"
                :class="show(accountError) && 'border-error/70'"
                :placeholder="t('signin.email.accountPh')"
                autofocus />
        </FormField>
        <FormField size="md" :label="t('auth.code.label')" for="email-login-code" :error="show(codeError)">
            <EmailCodeInput id="email-login-code" v-model="code" :send="send" :invalid="Boolean(show(codeError))" />
        </FormField>
        <TurnstileWidget />
        <button
            type="submit"
            class="btn btn-primary mt-2 h-11 min-h-11 w-full rounded-xl text-[15px]"
            :disabled="signin.busy.value">
            <span v-if="signin.busy.value" class="loading loading-spinner loading-xs" />
            {{ t('auth.login') }}
        </button>
        <button
            type="button"
            class="self-center text-[13.5px] text-base-content/60 hover:text-primary hover:underline"
            @click="emit('back')">
            {{ t('signin.passwordInstead') }}
        </button>
    </form>
</template>
