<script setup lang="ts">
import { ref } from 'vue'
import { RouterLink, useRoute, useRouter } from 'vue-router'
import AuthShell from '../../components/auth/AuthShell.vue'
import PasswordInput from '../../components/auth/PasswordInput.vue'
import FormField from '../../components/ui/FormField.vue'
import { useAuth } from '../../composables/useAuth'
import { useToast } from '../../composables/useToast'
import { useI18n } from '../../i18n'
import { errorText, serverText } from '../../i18n/server'
import { firstAllowedAdminPath, isSafeInternalPath } from '../../router'

const route = useRoute()
const router = useRouter()
const { login } = useAuth()
const { pushToast } = useToast()
const { t } = useI18n()

const username = ref('')
const password = ref('')
const submitting = ref(false)
const error = ref('')

async function handleSubmit() {
    error.value = ''
    if (!username.value.trim() || !password.value) {
        error.value = t('auth.err.credentials')
        return
    }
    submitting.value = true
    try {
        const res = await login(username.value.trim(), password.value, 'admin')
        pushToast('success', t('auth.admin.done', { group: serverText(res.user.group_name) }))
        const raw = route.query.redirect
        const target =
            isSafeInternalPath(raw) && raw.startsWith('/admin') && !raw.startsWith('/admin/login')
                ? raw
                : firstAllowedAdminPath(res.user)
        void router.replace(target)
    } catch (err) {
        error.value = errorText(err)
        password.value = ''
    } finally {
        submitting.value = false
    }
}
</script>

<template>
    <AuthShell variant="admin" :title="t('auth.admin.title')" :subtitle="t('auth.admin.sub')">
        <div
            v-if="error"
            role="alert"
            class="mt-6 flex items-start gap-2 rounded-xl bg-error/10 px-3.5 py-3 text-[13.5px] text-error">
            <span class="dot dot-error mt-1.5" />
            <span>{{ error }}</span>
        </div>

        <form class="mt-6 flex flex-col gap-4" novalidate @submit.prevent="handleSubmit">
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

            <button
                type="submit"
                class="btn btn-primary mt-2 h-11 min-h-11 w-full rounded-xl text-[15px]"
                :disabled="submitting">
                <span v-if="submitting" class="loading loading-spinner loading-xs" />
                {{ t(submitting ? 'auth.verifying' : 'auth.login') }}
            </button>
        </form>

        <template #footer>
            {{ t('auth.admin.notAdmin') }}
            <RouterLink to="/login" class="font-medium text-base-content hover:text-primary hover:underline">
                {{ t('auth.admin.toPortal') }}
            </RouterLink>
        </template>
    </AuthShell>
</template>
