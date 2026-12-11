<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { RouterLink, useRoute, useRouter } from 'vue-router'
import AuthShell from '../../components/auth/AuthShell.vue'
import PasswordInput from '../../components/auth/PasswordInput.vue'
import FormField from '../../components/ui/FormField.vue'
import Segmented from '../../components/ui/Segmented.vue'
import { useAuth } from '../../composables/useAuth'
import { useToast } from '../../composables/useToast'
import { isSafeInternalPath } from '../../router'
import { authApi } from '../../shared/api/modules/auth'

const route = useRoute()
const router = useRouter()
const { login, register } = useAuth()
const { pushToast } = useToast()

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
    if (u.length < 3 || u.length > 48) return '长度需在 3~48 个字符之间'
    if (!/^[a-z0-9_.-]+$/.test(u)) return '仅支持字母、数字、下划线、连字符和点号'
    return ''
})
const emailError = computed(() =>
    isRegister.value && email.value.trim() && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email.value.trim())
        ? '邮箱格式不正确'
        : '',
)
const passwordError = computed(() =>
    isRegister.value && (password.value.length < 6 || password.value.length > 128) ? '长度需在 6~128 个字符之间' : '',
)
const confirmError = computed(() =>
    isRegister.value && confirm.value !== password.value ? '两次输入的密码不一致' : '',
)
const show = (msg: string) => (attempted.value ? msg : '')

async function handleSubmit() {
    attempted.value = true
    error.value = ''
    if (!username.value.trim() || !password.value) {
        error.value = '请输入用户名和密码'
        return
    }
    if (usernameError.value || emailError.value || passwordError.value || confirmError.value) return
    submitting.value = true
    try {
        if (!isRegister.value) {
            const res = await login(username.value.trim(), password.value, 'portal')
            pushToast('success', `欢迎回来，${res.user.display_name}`)
        } else {
            const res = await register({
                username: username.value.trim(),
                display_name: displayName.value.trim(),
                email: email.value.trim(),
                password: password.value,
            })
            pushToast('success', `注册成功，已加入「${res.user.group_name}」`)
        }
        const raw = route.query.redirect
        const target =
            isSafeInternalPath(raw) && !raw.startsWith('/login') && !raw.startsWith('/admin') ? raw : '/portal'
        void router.replace(target)
    } catch (err) {
        error.value = err instanceof Error ? err.message : String(err)
        if (!isRegister.value) password.value = ''
    } finally {
        submitting.value = false
    }
}
</script>

<template>
    <AuthShell
        variant="portal"
        :title="isRegister ? '创建账户' : '登录 Thorn'"
        :subtitle="isRegister ? '注册后即可在门户中选购套餐、获取订阅链接。' : '登录后查看订阅、流量与到期时间。'">
        <Segmented
            v-if="allowRegister"
            :model-value="mode"
            class="mt-6"
            block
            label="登录或注册"
            :options="[
                { value: 'login', label: '登录' },
                { value: 'register', label: '注册' },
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
                label="用户名"
                for="portal-username"
                :error="show(usernameError)"
                :hint="isRegister ? '小写字母、数字、_ - .，3~48 位' : undefined">
                <input
                    id="portal-username"
                    v-model="username"
                    type="text"
                    autocomplete="username"
                    autocapitalize="off"
                    spellcheck="false"
                    class="input auth-input w-full"
                    :class="show(usernameError) && 'border-error/70'"
                    placeholder="请输入用户名"
                    autofocus />
            </FormField>

            <div v-if="isRegister" class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <FormField size="md" label="显示名称" for="portal-display-name">
                    <input
                        id="portal-display-name"
                        v-model="displayName"
                        type="text"
                        autocomplete="nickname"
                        class="input auth-input w-full"
                        placeholder="默认同用户名" />
                </FormField>
                <FormField size="md" label="邮箱（可选）" for="portal-email" :error="show(emailError)">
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

            <FormField size="md" label="密码" for="portal-password" :error="show(passwordError)">
                <PasswordInput
                    id="portal-password"
                    v-model="password"
                    :autocomplete="isRegister ? 'new-password' : 'current-password'"
                    :placeholder="isRegister ? '至少 6 个字符' : '请输入密码'"
                    :invalid="Boolean(show(passwordError))" />
            </FormField>

            <FormField size="md" v-if="isRegister" label="确认密码" for="portal-confirm" :error="show(confirmError)">
                <PasswordInput
                    id="portal-confirm"
                    v-model="confirm"
                    autocomplete="new-password"
                    placeholder="再输入一次"
                    :invalid="Boolean(show(confirmError))" />
            </FormField>

            <button
                type="submit"
                class="btn btn-primary mt-2 h-11 min-h-11 w-full rounded-xl text-[15px]"
                :disabled="submitting">
                <span v-if="submitting" class="loading loading-spinner loading-xs" />
                {{ isRegister ? '注册并进入门户' : submitting ? '正在登录…' : '登录' }}
            </button>
        </form>

        <template #footer>
            管理员？
            <RouterLink to="/admin/login" class="font-medium text-base-content hover:text-primary hover:underline">
                前往管理后台登录
            </RouterLink>
        </template>
    </AuthShell>
</template>
