<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useToast } from '../../composables/useToast'
import type { Signin } from '../../composables/useSignin'
import { useI18n } from '../../i18n'
import { errorText } from '../../i18n/server'
import { type PublicProvider, type SigninMethodsView, signinApi } from '../../shared/api/modules/signin'
import { passkeysSupported } from '../../shared/webauthn'
import TelegramLogin from './TelegramLogin.vue'

/**
 * 登录页密码表单下方的其他登录方式：Passkey、邮箱验证码和管理员配置的第三方登录。
 * 站点一个都没开时整块不显示。
 */
const props = defineProps<{
    signin: Signin
    /** 登录成功后要去的页面（登录页的 ?redirect=） */
    redirectPath?: string
    /** 邮箱验证码登录由登录页切换表单 */
    showEmailCode?: boolean
}>()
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
        (props.showEmailCode !== false && methods.value?.email_code) ||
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

const providerIcon: Record<string, string> = {
    github: 'M12 .5a11.5 11.5 0 0 0-3.64 22.41c.58.1.79-.25.79-.56v-2c-3.2.7-3.88-1.37-3.88-1.37-.53-1.33-1.28-1.69-1.28-1.69-1.05-.71.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.77 2.7 1.26 3.36.96.1-.75.4-1.26.73-1.55-2.55-.29-5.24-1.28-5.24-5.69 0-1.26.45-2.29 1.19-3.1-.12-.29-.52-1.46.11-3.05 0 0 .97-.31 3.17 1.18a11 11 0 0 1 5.77 0c2.2-1.49 3.17-1.18 3.17-1.18.63 1.59.23 2.76.11 3.05.74.81 1.19 1.84 1.19 3.1 0 4.42-2.7 5.4-5.26 5.68.41.36.78 1.06.78 2.14v3.17c0 .31.21.67.8.56A11.5 11.5 0 0 0 12 .5Z',
    google: 'M21.6 12.23c0-.68-.06-1.36-.18-2.02H12v3.83h5.4a4.6 4.6 0 0 1-2 3.03v2.5h3.23c1.9-1.75 2.97-4.32 2.97-7.34ZM12 22c2.7 0 4.96-.9 6.62-2.43l-3.23-2.5c-.9.6-2.04.96-3.39.96-2.6 0-4.81-1.76-5.6-4.13H3.07v2.6A10 10 0 0 0 12 22Zm-5.6-8.1a6 6 0 0 1 0-3.8V7.5H3.07a10 10 0 0 0 0 9ZM12 5.97c1.47 0 2.79.5 3.83 1.5l2.86-2.87A10 10 0 0 0 3.07 7.5L6.4 10.1C7.19 7.73 9.4 5.97 12 5.97Z',
}
const iconOf = (p: PublicProvider) => providerIcon[p.kind] ?? ''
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
            v-if="showEmailCode !== false && methods?.email_code"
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
            <svg v-if="iconOf(p)" viewBox="0 0 24 24" class="h-4.5 w-4.5" fill="currentColor" aria-hidden="true">
                <path :d="iconOf(p)" />
            </svg>
            <svg
                v-else
                viewBox="0 0 24 24"
                class="h-4.5 w-4.5"
                fill="none"
                stroke="currentColor"
                stroke-width="1.7"
                aria-hidden="true">
                <path d="M12 3.5 19 6v5c0 4-2.9 7.3-7 8.5-4.1-1.2-7-4.5-7-8.5V6Z" />
            </svg>
            {{ t('signin.with', { name: p.name }) }}
        </button>
        <TelegramLogin
            v-for="p in widgetProviders"
            :key="p.code"
            :bot="p.telegram_bot!"
            @auth="(data) => attempt(() => signin.widget(p, data))" />
    </div>
</template>
