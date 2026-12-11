<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import AuthShell from '../../components/auth/AuthShell.vue'
import PasswordInput from '../../components/auth/PasswordInput.vue'
import FormField from '../../components/ui/FormField.vue'
import { getCachedAuthConfig, useAuth } from '../../composables/useAuth'
import { useToast } from '../../composables/useToast'
import { useI18n } from '../../i18n'
import { serverText } from '../../i18n/server'
import { firstAllowedAdminPath } from '../../router'
import { authApi } from '../../shared/api/modules/auth'

const router = useRouter()
const { setup } = useAuth()
const { pushToast } = useToast()
const { t } = useI18n()

const INPUT = 'input auth-input w-full'

const username = ref('admin')
const displayName = ref('')
const password = ref('')
const confirm = ref('')
const setupToken = ref('')
const submitting = ref(false)
const attempted = ref(false)
const error = ref('')

const minLen = ref(getCachedAuthConfig()?.setup_min_password_len ?? 8)
const tokenRequired = ref(getCachedAuthConfig()?.setup_token_required ?? false)

onMounted(async () => {
    // 直接刷新到 /setup 时路由守卫已经拉过配置；这里兜底，确保令牌要求是最新的。
    if (getCachedAuthConfig()) return
    try {
        const cfg = await authApi.getConfig()
        minLen.value = cfg.setup_min_password_len
        tokenRequired.value = cfg.setup_token_required
    } catch {
        // 后端不可达时按默认值展示，提交时会得到明确错误
    }
})

const normalizedUsername = computed(() => username.value.trim().toLowerCase())

const usernameError = computed(() => {
    const u = normalizedUsername.value
    if (u.length < 3 || u.length > 48) return t('auth.err.length', { min: 3, max: 48 })
    if (!/^[a-z0-9_.-]+$/.test(u)) return t('auth.err.usernameChars')
    return ''
})
const passwordError = computed(() => {
    if (password.value.length < minLen.value) return t('auth.err.min', { n: minLen.value })
    if (password.value.length > 128) return t('auth.err.max', { n: 128 })
    return ''
})
const confirmError = computed(() => (confirm.value !== password.value ? t('auth.err.mismatch') : ''))
const tokenError = computed(() => (tokenRequired.value && !setupToken.value.trim() ? t('auth.err.token') : ''))

/** 0–4 的粗略强度：长度 + 字符种类，只用于提示，不做拦截。 */
const strength = computed(() => {
    const pw = password.value
    if (!pw) return 0
    let score = pw.length >= minLen.value ? 1 : 0
    if (pw.length >= 12) score++
    const kinds = [/[a-z]/, /[A-Z]/, /\d/, /[^A-Za-z0-9]/].filter((re) => re.test(pw)).length
    if (kinds >= 2) score++
    if (kinds >= 3 && pw.length >= 10) score++
    return Math.min(score, 4)
})
const STRENGTH_COLORS = ['', 'bg-error', 'bg-warning', 'bg-info', 'bg-success']

const show = (msg: string) => (attempted.value ? msg : '')

async function handleSubmit() {
    attempted.value = true
    error.value = ''
    if (usernameError.value || passwordError.value || confirmError.value || tokenError.value) return
    submitting.value = true
    try {
        const res = await setup({
            username: normalizedUsername.value,
            display_name: displayName.value.trim(),
            email: '',
            password: password.value,
            setup_token: setupToken.value.trim(),
        })
        pushToast('success', t('auth.setup.done', { name: res.user.username }))
        void router.replace(firstAllowedAdminPath(res.user))
    } catch (err) {
        const msg = err instanceof Error ? err.message : String(err)
        error.value = serverText(msg)
        // 别人抢先完成了初始化：直接去登录页
        if (msg.includes('已完成初始化')) {
            pushToast('info', serverText(msg))
            void router.replace({ name: 'admin-login' })
        }
    } finally {
        submitting.value = false
    }
}
</script>

<template>
    <AuthShell variant="setup" :title="t('auth.setup.title')" :subtitle="t('auth.setup.sub')">
        <div
            v-if="error"
            role="alert"
            class="mt-6 flex items-start gap-2 rounded-xl bg-error/10 px-3.5 py-3 text-[13.5px] text-error">
            <span class="dot dot-error mt-1.5" />
            <span>{{ error }}</span>
        </div>

        <form class="mt-6 flex flex-col gap-4" novalidate @submit.prevent="handleSubmit">
            <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <FormField
                    size="md"
                    :label="t('auth.username')"
                    for="setup-username"
                    required
                    :error="show(usernameError)">
                    <input
                        id="setup-username"
                        v-model="username"
                        type="text"
                        autocomplete="username"
                        autocapitalize="off"
                        spellcheck="false"
                        :class="[INPUT, show(usernameError) && 'border-error/70']" />
                </FormField>
                <FormField size="md" :label="t('auth.displayName')" for="setup-display">
                    <input
                        id="setup-display"
                        v-model="displayName"
                        type="text"
                        autocomplete="name"
                        :class="INPUT"
                        placeholder="Administrator" />
                </FormField>
            </div>

            <FormField size="md" :label="t('auth.password')" for="setup-password" required :error="show(passwordError)">
                <PasswordInput
                    id="setup-password"
                    v-model="password"
                    autocomplete="new-password"
                    :placeholder="t('auth.err.min', { n: minLen })"
                    :invalid="Boolean(show(passwordError))" />
                <div v-if="password" class="mt-2 flex items-center gap-2" aria-live="polite">
                    <div class="flex flex-1 gap-1">
                        <span
                            v-for="i in 4"
                            :key="i"
                            class="h-1 flex-1 rounded-full transition-colors"
                            :class="i <= strength ? STRENGTH_COLORS[strength] : 'bg-base-content/10'" />
                    </div>
                    <span class="w-10 text-right text-[11px] text-base-content/55">
                        {{ strength > 0 ? t(`auth.strength.${strength}`) : '' }}
                    </span>
                </div>
            </FormField>

            <FormField size="md" :label="t('auth.confirm')" for="setup-confirm" required :error="show(confirmError)">
                <PasswordInput
                    id="setup-confirm"
                    v-model="confirm"
                    autocomplete="new-password"
                    :placeholder="t('auth.confirmPh')"
                    :invalid="Boolean(show(confirmError))" />
            </FormField>

            <FormField
                size="md"
                v-if="tokenRequired"
                :label="t('auth.setup.token')"
                for="setup-token"
                required
                :error="show(tokenError)"
                :hint="t('auth.setup.tokenHint')">
                <input
                    id="setup-token"
                    v-model="setupToken"
                    type="password"
                    autocomplete="off"
                    :class="[INPUT, show(tokenError) && 'border-error/70']" />
            </FormField>

            <button
                type="submit"
                class="btn btn-primary mt-2 h-11 min-h-11 w-full rounded-xl text-[15px]"
                :disabled="submitting">
                <span v-if="submitting" class="loading loading-spinner loading-xs" />
                {{ t('auth.setup.submit') }}
            </button>
        </form>

        <p class="mt-6 text-[11.5px] leading-relaxed text-base-content/50">
            {{ t('auth.setup.unattended') }}
        </p>
    </AuthShell>
</template>
