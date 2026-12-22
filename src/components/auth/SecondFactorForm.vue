<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useToast } from '../../composables/useToast'
import type { Signin } from '../../composables/useSignin'
import { useI18n } from '../../i18n'
import { errorText } from '../../i18n/server'
import { signinApi } from '../../shared/api/modules/signin'
import { passkeysSupported } from '../../shared/webauthn'
import FormField from '../ui/FormField.vue'

/** 第一步登录成功、账户开了两步验证时，代替登录表单显示 */
const props = defineProps<{ signin: Signin }>()

const { pushToast } = useToast()
const { t } = useI18n()

const code = ref('')
const attempted = ref(false)
const cleaned = computed(() => code.value.replace(/\s+/g, ''))
/** 6 位数字验证码，或 xxxx-xxxx 形式的恢复码 */
const error = computed(() =>
    /^\d{6}$/.test(cleaned.value) || /^[a-z0-9]{4}-?[a-z0-9]{4}$/i.test(cleaned.value) ? '' : t('signin.mfa.err'),
)

/** Passkey 本身就算两个因素：手机不在身边时可以改用它，不必再输验证码 */
const passkey = ref(false)
onMounted(async () => {
    if (!passkeysSupported()) return
    try {
        passkey.value = (await signinApi.methods()).passkey
    } catch {
        // 读不到就不显示这个选项
    }
})

async function usePasskey() {
    try {
        await props.signin.passkey()
    } catch (err) {
        pushToast('error', errorText(err))
    }
}

async function submit() {
    attempted.value = true
    if (error.value) return
    try {
        await props.signin.secondFactor(cleaned.value)
    } catch (err) {
        pushToast('error', errorText(err))
        code.value = ''
    }
}
</script>

<template>
    <form class="mt-6 flex flex-col gap-4" novalidate @submit.prevent="submit">
        <p class="text-[13.5px] leading-relaxed text-base-content/65">{{ t('signin.mfa.sub') }}</p>
        <FormField size="md" :label="t('signin.mfa.code')" for="mfa-code" :error="attempted ? error : ''">
            <input
                id="mfa-code"
                v-model="code"
                type="text"
                inputmode="numeric"
                autocomplete="one-time-code"
                autocapitalize="off"
                spellcheck="false"
                maxlength="12"
                class="input auth-input num w-full tracking-[0.2em]"
                :class="attempted && error && 'border-error/70'"
                placeholder="123456"
                autofocus />
        </FormField>
        <button
            type="submit"
            class="btn btn-primary mt-2 h-11 min-h-11 w-full rounded-xl text-[15px]"
            :disabled="signin.busy.value">
            <span v-if="signin.busy.value" class="loading loading-spinner loading-xs" />
            {{ t('signin.mfa.submit') }}
        </button>
        <button
            v-if="passkey"
            type="button"
            class="btn h-11 min-h-11 w-full rounded-xl border-base-300 bg-base-100 text-[14px] font-normal shadow-none"
            :disabled="signin.busy.value"
            @click="usePasskey">
            {{ t('signin.mfa.passkey') }}
        </button>
        <button
            type="button"
            class="self-center text-[13.5px] text-base-content/60 hover:text-primary hover:underline"
            @click="signin.cancelSecondFactor()">
            {{ t('signin.mfa.back') }}
        </button>
    </form>
</template>
