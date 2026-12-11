<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { RouterLink, useRoute, useRouter } from 'vue-router'
import AuthShell from '../../components/auth/AuthShell.vue'
import PasswordInput from '../../components/auth/PasswordInput.vue'
import FormField from '../../components/ui/FormField.vue'
import Segmented from '../../components/ui/Segmented.vue'
import { useAuth } from '../../composables/useAuth'
import { useToast } from '../../composables/useToast'
import { useI18n } from '../../i18n'
import { errorText, serverText } from '../../i18n/server'
import { isSafeInternalPath } from '../../router'
import { authApi } from '../../shared/api/modules/auth'

const route = useRoute()
const router = useRouter()
const { login, register } = useAuth()
const { pushToast } = useToast()
const { t } = useI18n()

const allowRegister = ref(false)
const mode = ref<'login' | 'register'>('login')
const username = ref('')
const displayName = ref('')
const email = ref('')
const password = ref('')
const confirm = ref('')
const submitting = ref(false)
const attempted = ref(false)
const error = ref('')

const isRegister = computed(() => allowRegister.value && mode.value === 'register')

onMounted(async () => {
    try {
        const cfg = await authApi.getConfig()
        allowRegister.value = cfg.allow_register
        if (allowRegister.value && route.query.mode === 'register') mode.value = 'register'
    } catch {
        allowRegister.value = false
    }
})

function switchMode(next: 'login' | 'register') {
    mode.value = next
    error.value = ''
    attempted.value = false
}

// 注册时的前端校验与后端规则一致；登录时只要求非空
const usernameError = computed(() => {
    if (!isRegister.value) return ''
    const u = username.value.trim().toLowerCase()
    if (u.length < 3 || u.length > 48) return t('auth.err.length', { min: 3, max: 48 })
    if (!/^[a-z0-9_.-]+$/.test(u)) return t('auth.err.usernameChars')
    return ''
})
const emailError = computed(() =>
    isRegister.value && email.value.trim() && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email.value.trim())
        ? t('auth.err.email')
        : '',
)
const passwordError = computed(() =>
    isRegister.value && (password.value.length < 6 || password.value.length > 128)
        ? t('auth.err.length', { min: 6, max: 128 })
        : '',
)
const confirmError = computed(() =>
    isRegister.value && confirm.value !== password.value ? t('auth.err.mismatch') : '',
)
const show = (msg: string) => (attempted.value ? msg : '')

async function handleSubmit() {
    attempted.value = true
    error.value = ''
    if (!username.value.trim() || !password.value) {
        error.value = t('auth.err.credentials')
        return
    }
    if (usernameError.value || emailError.value || passwordError.value || confirmError.value) return
    submitting.value = true
    try {
        if (!isRegister.value) {
            const res = await login(username.value.trim(), password.value, 'portal')
            pushToast('success', t('auth.welcome', { name: res.user.display_name }))
        } else {
            const res = await register({
                username: username.value.trim(),
                display_name: displayName.value.trim(),
                email: email.value.trim(),
                password: password.value,
            })
            pushToast('success', t('auth.registered', { group: serverText(res.user.group_name) }))
        }
        const raw = route.query.redirect
        const target =
            isSafeInternalPath(raw) && !raw.startsWith('/login') && !raw.startsWith('/admin') ? raw : '/portal'
        void router.replace(target)
    } catch (err) {
        error.value = errorText(err)
        if (!isRegister.value) password.value = ''
    } finally {
        submitting.value = false
    }
}
</script>

<template>
    <AuthShell
        variant="portal"
        :title="t(isRegister ? 'auth.portal.registerTitle' : 'auth.portal.title')"
        :subtitle="t(isRegister ? 'auth.portal.registerSub' : 'auth.portal.sub')">
        <Segmented
            v-if="allowRegister"
            :model-value="mode"
            class="mt-6"
            block
            :label="t('auth.loginOrRegister')"
            :options="[
                { value: 'login', label: t('auth.login') },
                { value: 'register', label: t('auth.register') },
            ]"
            @update:model-value="switchMode" />

        <div
            v-if="error"
            role="alert"
            class="mt-5 flex items-start gap-2 rounded-xl bg-error/10 px-3.5 py-3 text-[13.5px] text-error">
            <span class="dot dot-error mt-1.5" />
            <span>{{ error }}</span>
        </div>

        <form class="mt-6 flex flex-col gap-4" novalidate @submit.prevent="handleSubmit">
            <FormField
                size="md"
                :label="t('auth.username')"
                for="portal-username"
                :error="show(usernameError)"
                :hint="isRegister ? t('auth.usernameHint') : undefined">
                <input
                    id="portal-username"
                    v-model="username"
                    type="text"
                    autocomplete="username"
                    autocapitalize="off"
                    spellcheck="false"
                    class="input auth-input w-full"
                    :class="show(usernameError) && 'border-error/70'"
                    :placeholder="t('auth.usernamePh')"
                    autofocus />
            </FormField>

            <div v-if="isRegister" class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <FormField size="md" :label="t('auth.displayName')" for="portal-display-name">
                    <input
                        id="portal-display-name"
                        v-model="displayName"
                        type="text"
                        autocomplete="nickname"
                        class="input auth-input w-full"
                        :placeholder="t('auth.displayNamePh')" />
                </FormField>
                <FormField size="md" :label="t('auth.emailOptional')" for="portal-email" :error="show(emailError)">
                    <input
                        id="portal-email"
                        v-model="email"
                        type="email"
                        autocomplete="email"
                        class="input auth-input w-full"
                        :class="show(emailError) && 'border-error/70'"
                        placeholder="you@example.com" />
                </FormField>
            </div>

            <FormField size="md" :label="t('auth.password')" for="portal-password" :error="show(passwordError)">
                <PasswordInput
                    id="portal-password"
                    v-model="password"
                    :autocomplete="isRegister ? 'new-password' : 'current-password'"
                    :placeholder="isRegister ? t('auth.err.min', { n: 6 }) : t('auth.passwordPh')"
                    :invalid="Boolean(show(passwordError))" />
            </FormField>

            <FormField
                size="md"
                v-if="isRegister"
                :label="t('auth.confirm')"
                for="portal-confirm"
                :error="show(confirmError)">
                <PasswordInput
                    id="portal-confirm"
                    v-model="confirm"
                    autocomplete="new-password"
                    :placeholder="t('auth.confirmPh')"
                    :invalid="Boolean(show(confirmError))" />
            </FormField>

            <button
                type="submit"
                class="btn btn-primary mt-2 h-11 min-h-11 w-full rounded-xl text-[15px]"
                :disabled="submitting">
                <span v-if="submitting" class="loading loading-spinner loading-xs" />
                {{ t(isRegister ? 'auth.registerSubmit' : submitting ? 'auth.loggingIn' : 'auth.login') }}
            </button>
        </form>

        <template #footer>
            {{ t('auth.portal.isAdmin') }}
            <RouterLink to="/admin/login" class="font-medium text-base-content hover:text-primary hover:underline">
                {{ t('auth.portal.toAdmin') }}
            </RouterLink>
        </template>
    </AuthShell>
</template>
