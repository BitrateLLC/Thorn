<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useToast } from '../../composables/useToast'
import type { Signin } from '../../composables/useSignin'
import { useI18n } from '../../i18n'
import { errorText } from '../../i18n/server'
import { type SigninMethodsView, signinApi } from '../../shared/api/modules/signin'
import { passkeysSupported } from '../../shared/webauthn'
import ProviderIcon from './ProviderIcon.vue'
import TelegramLogin from './TelegramLogin.vue'

/**
 * 登录页密码表单下方的其他登录方式：Passkey、邮箱验证码和管理员配置的第三方登录。
 * 站点一个都没开时整块不显示。
 */
defineProps<{
    signin: Signin
    /** 登录成功后要去的页面（登录页的 ?redirect=） */
    redirectPath?: string
}>()
/** 邮箱验证码登录要换一个表单，由登录页切换 */
const emit = defineEmits<{ (e: 'email-code'): void }>()

const { pushToast } = useToast()
const { t } = useI18n()

const methods = ref<SigninMethodsView | null>(null)
onMounted(async () => {
    try {
        methods.value = await signinApi.methods()
    } catch {
        methods.value = null
    }
})

const passkey = computed(() => Boolean(methods.value?.passkey) && passkeysSupported())
const redirectProviders = computed(() => methods.value?.providers.filter((p) => p.flow === 'redirect') ?? [])
const widgetProviders = computed(
    () => methods.value?.providers.filter((p) => p.flow === 'widget' && p.telegram_bot) ?? [],
)
const any = computed(
    () =>
        passkey.value ||
        methods.value?.email_code ||
        redirectProviders.value.length > 0 ||
        widgetProviders.value.length > 0,
)

async function attempt(fn: () => Promise<void>) {
    try {
        await fn()
    } catch (err) {
        pushToast('error', errorText(err))
    }
}
</script>

<template>
    <div v-if="any" class="mt-5 flex flex-col gap-2.5">
        <div class="flex items-center gap-3 text-[12.5px] text-base-content/45">
            <span class="h-px flex-1 bg-base-300" />
            {{ t('signin.or') }}
            <span class="h-px flex-1 bg-base-300" />
        </div>
        <button
            v-if="passkey"
            type="button"
            class="btn h-11 min-h-11 w-full rounded-xl border-base-300 bg-base-100 text-[14px] font-normal shadow-none"
            :disabled="signin.busy.value"
            @click="attempt(() => signin.passkey())">
            <svg
                viewBox="0 0 24 24"
                class="h-4.5 w-4.5"
                fill="none"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true">
                <circle cx="9" cy="8" r="4" />
                <path
                    d="M3 20c0-3.3 2.7-6 6-6 1.2 0 2.3.3 3.2.9M17.5 12a2.5 2.5 0 0 1 1 4.8V21l-1 1-1-1v-1l1-1-1-1v-1.2a2.5 2.5 0 0 1 1-4.8Z" />
            </svg>
            {{ t('signin.passkey') }}
        </button>
        <button
            v-if="methods?.email_code"
            type="button"
            class="btn h-11 min-h-11 w-full rounded-xl border-base-300 bg-base-100 text-[14px] font-normal shadow-none"
            @click="emit('email-code')">
            <svg
                viewBox="0 0 24 24"
                class="h-4.5 w-4.5"
                fill="none"
                stroke="currentColor"
                stroke-width="1.7"
                aria-hidden="true">
                <path d="M3.5 6.5h17v11h-17z" />
                <path d="m3.5 7 8.5 6 8.5-6" />
            </svg>
            {{ t('signin.emailCode') }}
        </button>
        <button
            v-for="p in redirectProviders"
            :key="p.code"
            type="button"
            class="btn h-11 min-h-11 w-full rounded-xl border-base-300 bg-base-100 text-[14px] font-normal shadow-none"
            :disabled="signin.busy.value"
            @click="attempt(() => signin.redirect(p, redirectPath))">
            <ProviderIcon :kind="p.kind" />
            {{ t('signin.with', { name: p.name }) }}
        </button>
        <TelegramLogin
            v-for="p in widgetProviders"
            :key="p.code"
            :bot="p.telegram_bot!"
            @auth="(data) => attempt(() => signin.widget(p, data))" />
    </div>
</template>
