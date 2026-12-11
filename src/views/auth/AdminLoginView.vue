<script setup lang="ts">
import { ref } from 'vue'
import { RouterLink, useRoute, useRouter } from 'vue-router'
import AuthShell from '../../components/auth/AuthShell.vue'
import PasswordInput from '../../components/auth/PasswordInput.vue'
import FormField from '../../components/ui/FormField.vue'
import { useAuth } from '../../composables/useAuth'
import { useToast } from '../../composables/useToast'
import { firstAllowedAdminPath, isSafeInternalPath } from '../../router'

const route = useRoute()
const router = useRouter()
const { login } = useAuth()
const { pushToast } = useToast()

const username = ref('')
const password = ref('')
const submitting = ref(false)
const error = ref('')

async function handleSubmit() {
    error.value = ''
    if (!username.value.trim() || !password.value) {
        error.value = '请输入管理员用户名和密码'
        return
    }
    submitting.value = true
    try {
        const res = await login(username.value.trim(), password.value, 'admin')
        pushToast('success', `已登录管理后台（${res.user.group_name}）`)
        const raw = route.query.redirect
        const target =
            isSafeInternalPath(raw) && raw.startsWith('/admin') && !raw.startsWith('/admin/login')
                ? raw
                : firstAllowedAdminPath(res.user)
        void router.replace(target)
    } catch (err) {
        error.value = err instanceof Error ? err.message : String(err)
        password.value = ''
    } finally {
        submitting.value = false
    }
}
</script>

<template>
    <AuthShell variant="admin" title="登录管理后台" subtitle="仅限具备后台访问权限（PBAC admin:access）的管理员账户。">
        <div
            v-if="error"
            role="alert"
            class="mt-6 flex items-start gap-2 rounded-xl bg-error/10 px-3.5 py-3 text-[13.5px] text-error">
            <span class="dot dot-error mt-1.5" />
            <span>{{ error }}</span>
        </div>

        <form class="mt-6 flex flex-col gap-4" novalidate @submit.prevent="handleSubmit">
            <FormField size="md" label="用户名" for="admin-username">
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

            <FormField size="md" label="密码" for="admin-password">
                <PasswordInput id="admin-password" v-model="password" placeholder="请输入密码" />
            </FormField>

            <button
                type="submit"
                class="btn btn-primary mt-2 h-11 min-h-11 w-full rounded-xl text-[15px]"
                :disabled="submitting">
                <span v-if="submitting" class="loading loading-spinner loading-xs" />
                {{ submitting ? '正在验证…' : '登录' }}
            </button>
        </form>

        <template #footer>
            不是管理员？
            <RouterLink to="/login" class="font-medium text-base-content hover:text-primary hover:underline">
                前往用户门户登录
            </RouterLink>
        </template>
    </AuthShell>
</template>
