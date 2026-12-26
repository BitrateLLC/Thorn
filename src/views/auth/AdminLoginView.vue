<script setup lang="ts">
import { computed, ref } from 'vue'
import { RouterLink, useRoute, useRouter } from 'vue-router'
import AuthShell from '../../components/auth/AuthShell.vue'
import EmailCodeLoginForm from '../../components/auth/EmailCodeLoginForm.vue'
import PasswordInput from '../../components/auth/PasswordInput.vue'
import SecondFactorForm from '../../components/auth/SecondFactorForm.vue'
import SigninOptions from '../../components/auth/SigninOptions.vue'
import TurnstileWidget from '../../components/auth/TurnstileWidget.vue'
import FormField from '../../components/ui/FormField.vue'
import { useSignin } from '../../composables/useSignin'
import { useToast } from '../../composables/useToast'
import { useI18n } from '../../i18n'
import { errorText, serverText } from '../../i18n/server'
import { firstAllowedAdminPath, isSafeInternalPath } from '../../router'
import { HttpError } from '../../shared/http/client'

const route = useRoute()
const router = useRouter()
const { pushToast } = useToast()
const { t } = useI18n()

const username = ref('')
const password = ref('')
const emailMode = ref(false)

const redirectPath = computed(() => {
    const raw = route.query.redirect
    return isSafeInternalPath(raw) && raw.startsWith('/admin') && !raw.startsWith('/admin/login') ? raw : undefined
})

const signin = useSignin('admin', (user) => {
    pushToast('success', t('auth.admin.done', { group: serverText(user.group_name) }))
    void router.replace(redirectPath.value ?? firstAllowedAdminPath(user))
})
const submitting = signin.busy

async function handleSubmit() {
    if (!username.value.trim() || !password.value) {
        pushToast('error', t('auth.err.credentials'))
        return
    }
    try {
        await signin.password(username.value.trim(), password.value)
    } catch (err) {
        pushToast('error', errorText(err))
        if (err instanceof HttpError && err.status === 401) password.value = ''
    }
}
</script>

<template>
    <AuthShell
        variant="admin"
        :title="t(signin.ticket.value ? 'signin.mfa.title' : 'auth.admin.title')"
        :subtitle="signin.ticket.value ? '' : t('auth.admin.sub')">
        <SecondFactorForm v-if="signin.ticket.value" :signin="signin" />
        <EmailCodeLoginForm v-else-if="emailMode" :signin="signin" @back="emailMode = false" />
        <form v-else class="mt-6 flex flex-col gap-4" novalidate @submit.prevent="handleSubmit">
            <FormField size="md" :label="t('auth.username')" for="admin-username">
                <input
                    id="admin-username"
                    v-model="username"
                    type="text"
                    autocomplete="username"
                    autocapitalize="off"
                    spellcheck="false"
                    class="input auth-input w-full"
                    placeholder="admin"
                    autofocus />
            </FormField>

            <FormField size="md" :label="t('auth.password')" for="admin-password">
                <PasswordInput id="admin-password" v-model="password" :placeholder="t('auth.passwordPh')" />
            </FormField>

            <TurnstileWidget />

            <button
                type="submit"
                class="btn btn-primary mt-2 h-11 min-h-11 w-full rounded-xl text-[15px]"
                :disabled="submitting">
                <span v-if="submitting" class="loading loading-spinner loading-xs" />
                {{ t(submitting ? 'auth.verifying' : 'auth.login') }}
            </button>
        </form>
        <SigninOptions
            v-if="!signin.ticket.value && !emailMode"
            :signin="signin"
            :redirect-path="redirectPath"
            @email-code="emailMode = true" />

        <template #footer>
            {{ t('auth.admin.notAdmin') }}
            <RouterLink to="/login" class="font-medium text-base-content hover:text-primary hover:underline">
                {{ t('auth.admin.toPortal') }}
            </RouterLink>
        </template>
    </AuthShell>
</template>
