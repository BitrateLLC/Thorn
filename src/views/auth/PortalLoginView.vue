<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { RouterLink, useRoute, useRouter } from 'vue-router'
import AuthShell from '../../components/auth/AuthShell.vue'
import EmailCodeInput from '../../components/auth/EmailCodeInput.vue'
import EmailCodeLoginForm from '../../components/auth/EmailCodeLoginForm.vue'
import PasswordInput from '../../components/auth/PasswordInput.vue'
import SecondFactorForm from '../../components/auth/SecondFactorForm.vue'
import SigninOptions from '../../components/auth/SigninOptions.vue'
import TurnstileWidget from '../../components/auth/TurnstileWidget.vue'
import FormField from '../../components/ui/FormField.vue'
import Segmented from '../../components/ui/Segmented.vue'
import { useAuth } from '../../composables/useAuth'
import { useSignin } from '../../composables/useSignin'
import { useToast } from '../../composables/useToast'
import { useI18n } from '../../i18n'
import { errorText, serverText } from '../../i18n/server'
import { isSafeInternalPath } from '../../router'
import { authApi } from '../../shared/api/modules/auth'
import { HttpError } from '../../shared/http/client'

const route = useRoute()
const router = useRouter()
const { register } = useAuth()
const { pushToast } = useToast()
const { t } = useI18n()

const onRegisterPage = computed(() => route.name === 'portal-register')
const allowRegister = ref(onRegisterPage.value)
/** 站点开启了邮件：可以找回密码 */
const emailEnabled = ref(false)
/** 注册需用验证码确认邮箱 */
const emailRequired = ref(false)
/** 只允许这些域名的邮箱注册；为空时不限制 */
const emailDomains = ref<string[]>([])
const emailNeeded = computed(() => emailRequired.value || emailDomains.value.length > 0)
type Mode = 'login' | 'register' | 'reset' | 'email'
/** 登录页里的找回密码、验证码登录；登录和注册由网址决定 */
const loginStep = ref<'reset' | 'email' | null>(null)
const mode = computed<Mode>(() => (onRegisterPage.value ? 'register' : (loginStep.value ?? 'login')))
const username = ref('')
/** 离开过用户名输入框 */
const usernameLeft = ref(false)
const displayName = ref('')
const email = ref('')
const password = ref('')
const confirm = ref('')
const emailCode = ref('')
/** 找回密码：用户名或邮箱 */
const account = ref('')
const submitting = ref(false)
const attempted = ref(false)

const isRegister = computed(() => allowRegister.value && mode.value === 'register')
const isReset = computed(() => emailEnabled.value && mode.value === 'reset')
/** 注册和找回密码都要设新密码，校验规则相同 */
const settingPassword = computed(() => isRegister.value || isReset.value)

onMounted(async () => {
    try {
        const cfg = await authApi.getConfig()
        allowRegister.value = cfg.allow_register
        emailEnabled.value = cfg.email_enabled
        emailRequired.value = cfg.register_email_required
        emailDomains.value = cfg.register_email_domains
    } catch {
        allowRegister.value = false
    }
    if (!allowRegister.value && onRegisterPage.value) switchMode('login')
})

const redirectPath = computed(() => {
    const raw = route.query.redirect
    return isSafeInternalPath(raw) && !/^\/(login|register|admin)/.test(raw) ? raw : undefined
})
const signin = useSignin('portal', (user) => {
    pushToast('success', t('auth.welcome', { name: user.display_name }))
    void router.replace(redirectPath.value ?? '/portal')
})

function switchMode(next: Mode) {
    if (next === 'reset' && !account.value) account.value = username.value.trim()
    loginStep.value = next === 'reset' || next === 'email' ? next : null
    const page = next === 'register' ? 'portal-register' : 'portal-login'
    if (route.name !== page) void router.replace({ name: page, query: route.query })
    attempted.value = false
    usernameLeft.value = false
    emailCode.value = ''
    password.value = ''
    confirm.value = ''
}

// 注册时的前端校验与后端规则一致；登录时只要求非空
const usernameError = computed(() => {
    if (!isRegister.value) return ''
    const u = username.value.trim().toLowerCase()
    if (/[^a-z0-9_.-]/.test(u)) return t('auth.err.usernameChars')
    if (u.length < 3 || u.length > 48) return t('auth.err.length', { min: 3, max: 48 })
    return ''
})
/** 边输入边提示；太短要等离开输入框才提示，免得刚打第一个字就报错 */
const shownUsernameError = computed(() => {
    const typed = username.value.trim()
    const tooShortYet = typed.length < 3 && !/[^a-z0-9_.-]/i.test(typed) && !usernameLeft.value
    return attempted.value || (typed && !tooShortYet) ? usernameError.value : ''
})
const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/
const emailError = computed(() => {
    if (!isRegister.value) return ''
    const e = email.value.trim()
    if (!e) return emailNeeded.value ? t('auth.err.emailRequired') : ''
    if (!EMAIL_RE.test(e)) return t('auth.err.email')
    const domain = e.slice(e.lastIndexOf('@') + 1).toLowerCase()
    if (emailDomains.value.length === 0 || emailDomains.value.includes(domain)) return ''
    const shown = emailDomains.value.slice(0, 5).join(t('auth.listSeparator'))
    return t('auth.err.emailDomain', { domains: emailDomains.value.length > 5 ? `${shown} …` : shown })
})
const codeError = computed(() =>
    (isReset.value || (isRegister.value && emailRequired.value)) && !/^\d{6}$/.test(emailCode.value)
        ? t('auth.err.code')
        : '',
)
const accountError = computed(() => (isReset.value && !account.value.trim() ? t('auth.reset.accountPh') : ''))
const passwordError = computed(() =>
    settingPassword.value && (password.value.length < 6 || password.value.length > 128)
        ? t('auth.err.length', { min: 6, max: 128 })
        : '',
)
const confirmError = computed(() =>
    settingPassword.value && confirm.value !== password.value ? t('auth.err.mismatch') : '',
)

/** 发验证码前只检查邮箱 / 账户这一项，不把还没填的其他字段标红 */
function sendRegisterCode() {
    if (emailError.value) {
        pushToast('error', emailError.value)
        return null
    }
    return authApi.sendEmailCode({ purpose: 'register', email: email.value.trim() })
}
function sendResetCode() {
    if (accountError.value) {
        pushToast('error', t('auth.err.account'))
        return null
    }
    return authApi.sendEmailCode({ purpose: 'reset', account: account.value.trim() })
}

async function handleReset() {
    attempted.value = true
    if (accountError.value || codeError.value || passwordError.value || confirmError.value) return
    submitting.value = true
    try {
        await authApi.resetPassword({ account: account.value.trim(), code: emailCode.value, password: password.value })
        pushToast('success', t('auth.reset.done'))
        if (!account.value.includes('@')) username.value = account.value.trim()
        switchMode('login')
    } catch (err) {
        pushToast('error', errorText(err))
    } finally {
        submitting.value = false
    }
}
const show = (msg: string) => (attempted.value ? msg : '')

async function handleSubmit() {
    if (isReset.value) return handleReset()
    attempted.value = true
    if (!username.value.trim() || !password.value) {
        pushToast('error', t('auth.err.credentials'))
        return
    }
    if (usernameError.value || emailError.value || codeError.value || passwordError.value || confirmError.value) return
    submitting.value = true
    try {
        if (!isRegister.value) {
            // 成功后由 useSignin 跳转；要两步验证时停在这里等验证码
            await signin.password(username.value.trim(), password.value)
            return
        }
        const res = await register({
            username: username.value.trim(),
            display_name: displayName.value.trim(),
            email: email.value.trim(),
            password: password.value,
            email_code: emailRequired.value ? emailCode.value : undefined,
        })
        pushToast('success', t('auth.registered', { group: serverText(res.user.group_name) }))
        void router.replace(redirectPath.value ?? '/portal')
    } catch (err) {
        pushToast('error', errorText(err))
        if (err instanceof HttpError && err.status === 401) password.value = ''
    } finally {
        submitting.value = false
    }
}
</script>

<template>
    <AuthShell
        variant="portal"
        :title="
            t(
                signin.ticket.value
                    ? 'signin.mfa.title'
                    : isReset
                      ? 'auth.reset.title'
                      : isRegister
                        ? 'auth.portal.registerTitle'
                        : 'auth.portal.title',
            )
        "
        :subtitle="
            signin.ticket.value
                ? ''
                : t(isReset ? 'auth.reset.sub' : isRegister ? 'auth.portal.registerSub' : 'auth.portal.sub')
        ">
        <SecondFactorForm v-if="signin.ticket.value" :signin="signin" />
        <EmailCodeLoginForm v-else-if="mode === 'email'" :signin="signin" @back="switchMode('login')" />
        <template v-else>
            <Segmented
                v-if="allowRegister && !isReset"
                :model-value="mode"
                class="mt-6"
                block
                :label="t('auth.loginOrRegister')"
                :options="[
                    { value: 'login', label: t('auth.login') },
                    { value: 'register', label: t('auth.register') },
                ]"
                @update:model-value="switchMode" />

            <!-- 找回密码 -->
            <form v-if="isReset" class="mt-6 flex flex-col gap-4" novalidate @submit.prevent="handleSubmit">
                <FormField size="md" :label="t('auth.reset.account')" for="reset-account" :error="show(accountError)">
                    <input
                        id="reset-account"
                        v-model="account"
                        type="text"
                        autocomplete="username"
                        autocapitalize="off"
                        spellcheck="false"
                        class="input auth-input w-full"
                        :class="show(accountError) && 'border-error/70'"
                        :placeholder="t('auth.reset.accountPh')"
                        autofocus />
                </FormField>
                <FormField size="md" :label="t('auth.code.label')" for="reset-code" :error="show(codeError)">
                    <EmailCodeInput
                        id="reset-code"
                        v-model="emailCode"
                        :send="sendResetCode"
                        :invalid="Boolean(show(codeError))" />
                </FormField>
                <FormField size="md" :label="t('auth.reset.newPassword')" for="reset-password" :error="show(passwordError)">
                    <PasswordInput
                        id="reset-password"
                        v-model="password"
                        autocomplete="new-password"
                        :placeholder="t('auth.err.min', { n: 6 })"
                        :invalid="Boolean(show(passwordError))" />
                </FormField>
                <FormField size="md" :label="t('auth.confirm')" for="reset-confirm" :error="show(confirmError)">
                    <PasswordInput
                        id="reset-confirm"
                        v-model="confirm"
                        autocomplete="new-password"
                        :placeholder="t('auth.confirmPh')"
                        :invalid="Boolean(show(confirmError))" />
                </FormField>
                <TurnstileWidget />

                <button
                    type="submit"
                    class="btn btn-primary mt-2 h-11 min-h-11 w-full rounded-xl text-[15px]"
                    :disabled="submitting">
                    <span v-if="submitting" class="loading loading-spinner loading-xs" />
                    {{ t('auth.reset.submit') }}
                </button>
                <button
                    type="button"
                    class="self-center text-[13.5px] text-base-content/60 hover:text-primary hover:underline"
                    @click="switchMode('login')">
                    {{ t('auth.reset.back') }}
                </button>
            </form>

            <form v-else class="mt-6 flex flex-col gap-4" novalidate @submit.prevent="handleSubmit">
                <FormField
                    size="md"
                    :label="t('auth.username')"
                    for="portal-username"
                    :error="shownUsernameError">
                    <input
                        id="portal-username"
                        v-model="username"
                        type="text"
                        autocomplete="username"
                        autocapitalize="off"
                        spellcheck="false"
                        class="input auth-input w-full"
                        :class="shownUsernameError && 'border-error/70'"
                        :placeholder="t('auth.usernamePh')"
                        autofocus
                        @blur="usernameLeft = true" />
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
                    <FormField
                        size="md"
                        :label="t(emailNeeded ? 'auth.email' : 'auth.emailOptional')"
                        for="portal-email"
                        :error="show(emailError)">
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

                <FormField
                    v-if="isRegister && emailRequired"
                    size="md"
                    :label="t('auth.code.label')"
                    for="portal-code"
                    :error="show(codeError)">
                    <EmailCodeInput
                        id="portal-code"
                        v-model="emailCode"
                        :send="sendRegisterCode"
                        :invalid="Boolean(show(codeError))" />
                </FormField>

                <FormField size="md" :label="t('auth.password')" for="portal-password" :error="show(passwordError)">
                    <template v-if="!isRegister && emailEnabled" #aside>
                        <button
                            type="button"
                            class="shrink-0 text-[12.5px] text-base-content/55 hover:text-primary hover:underline"
                            @click="switchMode('reset')">
                            {{ t('auth.forgot') }}
                        </button>
                    </template>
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

                <TurnstileWidget />

                <button
                    type="submit"
                    class="btn btn-primary mt-2 h-11 min-h-11 w-full rounded-xl text-[15px]"
                    :disabled="submitting">
                    <span v-if="submitting" class="loading loading-spinner loading-xs" />
                    {{ t(isRegister ? 'auth.registerSubmit' : submitting ? 'auth.loggingIn' : 'auth.login') }}
                </button>
            </form>
            <SigninOptions
                v-if="mode === 'login'"
                :signin="signin"
                :redirect-path="redirectPath"
                @email-code="switchMode('email')" />
        </template>

        <template #footer>
            {{ t('auth.portal.isAdmin') }}
            <RouterLink to="/admin/login" class="font-medium text-base-content hover:text-primary hover:underline">
                {{ t('auth.portal.toAdmin') }}
            </RouterLink>
        </template>
    </AuthShell>
</template>
