<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useAuth } from '@thorn/shared/useAuth'
import { useToast } from '@thorn/ui/useToast'
import { useI18n } from '@thorn/i18n'
import { errorText, serverText } from '@thorn/i18n/server'
import { formatTimeAgo } from '@thorn/shared/utils/format'
import EmailCodeInput from '@thorn/shared/auth/EmailCodeInput.vue'
import PasswordInput from '@thorn/shared/auth/PasswordInput.vue'
import { authApi } from '@thorn/api/auth'
import { type Proof, signinApi } from '@thorn/api/signin'
import ProofField from '@thorn/shared/account/ProofField.vue'
import SecurityPanel from '@thorn/shared/account/SecurityPanel.vue'
import ApiKeysCard from './ApiKeysCard.vue'
import ModalShell from '@thorn/ui/ModalShell.vue'
import FormField from '@thorn/ui/FormField.vue'

/** 没有云主机的站点不用显示 API 密钥 */
defineProps<{ servers: boolean }>()

const MIN_PASSWORD = 6

const { user, updateProfile } = useAuth()
const { pushToast } = useToast()
const { t } = useI18n()

const dialog = ref<'profile' | 'password' | null>(null)
const saving = ref(false)
const attempted = ref(false)

const displayName = ref('')
const email = ref('')
const currentPassword = ref('')
const newPassword = ref('')
const confirmPassword = ref('')
const emailCode = ref('')

/** 站点开启了邮件时，换绑邮箱要用发到新邮箱的验证码确认 */
const emailEnabled = ref(false)
onMounted(async () => {
    try {
        emailEnabled.value = (await authApi.getConfig()).email_enabled
    } catch {
        emailEnabled.value = false
    }
})
const emailChanged = computed(() => {
    const next = email.value.trim()
    return next !== '' && next.toLowerCase() !== (user.value?.email ?? '').trim().toLowerCase()
})
const needsCode = computed(() => emailEnabled.value && emailChanged.value)
const emailError = computed(() =>
    email.value.trim() && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email.value.trim()) ? t('auth.err.email') : '',
)
const codeError = computed(() => (needsCode.value && !/^\d{6}$/.test(emailCode.value) ? t('auth.err.code') : ''))

/** 换绑邮箱前确认是本人：能收邮件的人就能重置密码 */
const proofKind = ref<Proof>('none')
const proof = ref('')
async function loadProof() {
    try {
        proofKind.value = (await signinApi.security()).proof
    } catch {
        proofKind.value = 'password'
    }
}

function sendBindCode() {
    if (emailError.value) {
        pushToast('error', emailError.value)
        return null
    }
    if (proofKind.value !== 'none' && !proof.value.trim()) {
        pushToast('error', t('security.proof.title'))
        return null
    }
    return authApi.sendBindCode(email.value.trim(), proof.value).catch((err: unknown) => {
        // 弹窗开久了，刚才不用确认的现在可能要确认
        void loadProof()
        throw err
    })
}

const rows = computed(() => [
    { label: t('auth.displayName'), value: user.value?.display_name },
    { label: t('auth.email'), value: user.value?.email || t('portal.account.noEmail') },
    { label: t('portal.account.username'), value: user.value?.username },
    { label: t('portal.account.group'), value: serverText(user.value?.group_name ?? '') },
    {
        label: t('portal.account.lastLogin'),
        value: user.value?.last_login_at ? formatTimeAgo(user.value.last_login_at) : '—',
    },
])

const nameError = computed(() => (displayName.value.trim() ? '' : t('portal.account.needName')))
const currentError = computed(() => (currentPassword.value ? '' : t('portal.account.needCurrent')))
const newError = computed(() => {
    if (newPassword.value.trim().length < MIN_PASSWORD) return t('auth.err.min', { n: MIN_PASSWORD })
    return newPassword.value === currentPassword.value ? t('portal.account.samePassword') : ''
})
const confirmError = computed(() => (confirmPassword.value === newPassword.value ? '' : t('auth.err.mismatch')))
const shown = (msg: string) => (attempted.value ? msg : '')

function open(which: 'profile' | 'password') {
    displayName.value = user.value?.display_name ?? ''
    email.value = user.value?.email ?? ''
    currentPassword.value = ''
    newPassword.value = ''
    confirmPassword.value = ''
    emailCode.value = ''
    proof.value = ''
    if (which === 'profile') void loadProof()
    attempted.value = false
    dialog.value = which
}

function close() {
    if (!saving.value) dialog.value = null
}

async function save(payload: Parameters<typeof updateProfile>[0], done: string) {
    saving.value = true
    try {
        await updateProfile(payload)
        dialog.value = null
        pushToast('success', done)
    } catch (err) {
        pushToast('error', errorText(err))
    } finally {
        saving.value = false
    }
}

function saveProfile() {
    attempted.value = true
    if (nameError.value || emailError.value || codeError.value) return
    void save(
        {
            display_name: displayName.value.trim(),
            email: email.value.trim(),
            email_code: needsCode.value ? emailCode.value : undefined,
        },
        t('portal.account.profileSaved'),
    )
}

function savePassword() {
    attempted.value = true
    if (currentError.value || newError.value || confirmError.value || !user.value) return
    void save(
        {
            display_name: user.value.display_name,
            email: user.value.email,
            current_password: currentPassword.value,
            new_password: newPassword.value,
        },
        t('portal.account.passwordSaved'),
    )
}
</script>

<template>
    <div class="flex flex-col gap-5">
        <section class="portal-card">
            <div class="portal-card-head">
                <h2 class="portal-card-title">{{ t('portal.account.profile') }}</h2>
                <button type="button" class="portal-btn-ghost -mr-3" @click="open('profile')">
                    {{ t('portal.account.edit') }}
                </button>
            </div>
            <dl class="divide-y divide-base-300/50 px-6 py-1.5">
                <div v-for="r in rows" :key="r.label" class="flex items-baseline gap-6 py-3.5 text-[14.5px]">
                    <dt class="w-28 shrink-0 text-base-content/60">{{ r.label }}</dt>
                    <dd class="num min-w-0 flex-1 truncate" :title="r.value ?? ''">{{ r.value ?? '—' }}</dd>
                </div>
            </dl>
        </section>

        <section class="portal-card flex flex-wrap items-center gap-4 px-6 py-5">
            <div class="min-w-0 flex-1 basis-60">
                <h2 class="portal-card-title">{{ t('portal.account.password') }}</h2>
                <p class="portal-card-sub">{{ t('portal.account.passwordHint') }}</p>
            </div>
            <button type="button" class="portal-btn-outline" @click="open('password')">
                {{ t('portal.account.changePassword') }}
            </button>
        </section>

        <section class="portal-card">
            <div class="portal-card-head">
                <h2 class="portal-card-title">{{ t('security.title') }}</h2>
            </div>
            <SecurityPanel />
        </section>

        <ApiKeysCard v-if="servers" />

        <ModalShell
            :open="dialog === 'profile'"
            :title="t('portal.account.edit')"
            width="max-w-md"
            body-class="px-5 py-5"
            @close="close">
            <form id="portal-profile-form" class="flex flex-col gap-4" novalidate @submit.prevent="saveProfile">
                <FormField size="md" :label="t('auth.displayName')" for="prof-name" :error="shown(nameError)">
                    <input
                        id="prof-name"
                        data-autofocus
                        v-model="displayName"
                        type="text"
                        autocomplete="nickname"
                        class="input auth-input w-full" />
                </FormField>
                <FormField size="md" :label="t('auth.email')" for="prof-email" :error="shown(emailError)">
                    <input
                        id="prof-email"
                        v-model="email"
                        type="email"
                        autocomplete="email"
                        class="input auth-input w-full"
                        :class="shown(emailError) && 'border-error/70'"
                        placeholder="you@example.com" />
                </FormField>
                <ProofField v-if="needsCode" id="prof-proof" v-model="proof" :kind="proofKind" />
                <FormField
                    v-if="needsCode"
                    size="md"
                    :label="t('auth.code.label')"
                    for="prof-code"
                    :error="shown(codeError)">
                    <EmailCodeInput
                        id="prof-code"
                        v-model="emailCode"
                        :send="sendBindCode"
                        :invalid="Boolean(shown(codeError))" />
                </FormField>
            </form>
            <template #footer>
                <button type="button" class="portal-btn-ghost" @click="close">{{ t('common.cancel') }}</button>
                <button
                    type="submit"
                    form="portal-profile-form"
                    class="portal-btn-primary !h-10 !shadow-none"
                    :disabled="saving">
                    <span v-if="saving" class="loading loading-spinner loading-xs" />
                    {{ t('common.save') }}
                </button>
            </template>
        </ModalShell>

        <ModalShell
            :open="dialog === 'password'"
            :title="t('portal.account.changePassword')"
            width="max-w-md"
            body-class="px-5 py-5"
            @close="close">
            <form id="portal-password-form" class="flex flex-col gap-4" novalidate @submit.prevent="savePassword">
                <!-- 让密码管理器知道要更新哪个账号 -->
                <input type="text" class="hidden" autocomplete="username" :value="user?.username" readonly />
                <FormField
                    size="md"
                    :label="t('portal.account.currentPassword')"
                    for="prof-cur-pw"
                    :error="shown(currentError)">
                    <PasswordInput
                        id="prof-cur-pw"
                        autofocus
                        v-model="currentPassword"
                        :invalid="!!shown(currentError)" />
                </FormField>
                <FormField
                    size="md"
                    :label="t('portal.account.newPassword')"
                    for="prof-new-pw"
                    :error="shown(newError)">
                    <PasswordInput
                        id="prof-new-pw"
                        v-model="newPassword"
                        autocomplete="new-password"
                        :placeholder="t('auth.err.min', { n: MIN_PASSWORD })"
                        :invalid="!!shown(newError)" />
                </FormField>
                <FormField
                    size="md"
                    :label="t('portal.account.confirmPassword')"
                    for="prof-confirm-pw"
                    :error="shown(confirmError)">
                    <PasswordInput
                        id="prof-confirm-pw"
                        v-model="confirmPassword"
                        autocomplete="new-password"
                        :invalid="!!shown(confirmError)" />
                </FormField>
            </form>
            <template #footer>
                <button type="button" class="portal-btn-ghost" @click="close">{{ t('common.cancel') }}</button>
                <button
                    type="submit"
                    form="portal-password-form"
                    class="portal-btn-primary !h-10 !shadow-none"
                    :disabled="saving">
                    <span v-if="saving" class="loading loading-spinner loading-xs" />
                    {{ t('portal.account.changePassword') }}
                </button>
            </template>
        </ModalShell>
    </div>
</template>
