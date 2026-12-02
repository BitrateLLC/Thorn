<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { RouterLink, useRoute, useRouter } from 'vue-router'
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
const submitting = ref(false)
const error = ref('')

onMounted(async () => {
    try {
        const cfg = await authApi.getConfig()
        allowRegister.value = cfg.allow_register
        if (!allowRegister.value) mode.value = 'login'
        else if (route.query.mode === 'register') mode.value = 'register'
    } catch {
        allowRegister.value = false
    }
})

function switchMode(next: 'login' | 'register') {
    mode.value = next
    error.value = ''
}

async function handleSubmit() {
    error.value = ''
    if (!username.value.trim() || !password.value) {
        error.value = '请输入用户名和密码'
        return
    }
    submitting.value = true
    try {
        if (mode.value === 'login') {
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
    } finally {
        submitting.value = false
    }
}
</script>

<template>
    <div class="flex min-h-screen items-center justify-center px-4 py-10">
        <div class="panel rise w-full max-w-md px-6 py-7">
            <div class="flex items-center gap-2.5">
                <svg viewBox="0 0 24 24" class="h-6 w-6 shrink-0" aria-hidden="true">
                    <defs>
                        <linearGradient
                            id="thorn-portal-mark"
                            x1="3.5"
                            y1="2.5"
                            x2="20.5"
                            y2="21.5"
                            gradientUnits="userSpaceOnUse">
                            <stop stop-color="#ffd79a" />
                            <stop offset="1" stop-color="#df7c1e" />
                        </linearGradient>
                    </defs>
                    <path d="M12 1.6 22.4 12 12 22.4 1.6 12Z" fill="url(#thorn-portal-mark)" />
                    <path d="M12 6.2 17.8 12 12 17.8 6.2 12Z" fill="#0c0f14" fill-opacity="0.62" />
                </svg>
                <div>
                    <h1 class="text-[16px] font-semibold tracking-tight">Thorn 用户门户</h1>
                    <p class="sub">前台账户登录与服务状态查询</p>
                </div>
            </div>

            <div v-if="allowRegister" class="glass-soft mt-5 flex gap-1 rounded-lg p-1">
                <button
                    type="button"
                    class="flex-1 rounded-md py-1.5 text-[12px] transition-colors"
                    :class="
                        mode === 'login'
                            ? 'bg-base-content/[0.1] font-medium text-base-content'
                            : 'text-base-content/60 hover:text-base-content'
                    "
                    @click="switchMode('login')">
                    账户登录
                </button>
                <button
                    type="button"
                    class="flex-1 rounded-md py-1.5 text-[12px] transition-colors"
                    :class="
                        mode === 'register'
                            ? 'bg-base-content/[0.1] font-medium text-base-content'
                            : 'text-base-content/60 hover:text-base-content'
                    "
                    @click="switchMode('register')">
                    注册新账户
                </button>
            </div>

            <div
                v-if="error"
                class="mt-4 flex items-start gap-2 rounded-lg bg-error/10 px-3 py-2 text-[12px] text-error">
                <span class="dot dot-error mt-1.5" />
                <span>{{ error }}</span>
            </div>

            <form class="mt-4 flex flex-col gap-3.5" @submit.prevent="handleSubmit">
                <div>
                    <label class="field-label" for="portal-username">用户名</label>
                    <input
                        id="portal-username"
                        v-model="username"
                        type="text"
                        autocomplete="username"
                        class="input input-sm num w-full"
                        placeholder="请输入用户名"
                        required />
                </div>

                <template v-if="allowRegister && mode === 'register'">
                    <div>
                        <label class="field-label" for="portal-display-name">显示名称</label>
                        <input
                            id="portal-display-name"
                            v-model="displayName"
                            type="text"
                            class="input input-sm w-full"
                            placeholder="留空默认与用户名一致" />
                    </div>
                    <div>
                        <label class="field-label" for="portal-email">邮箱（可选）</label>
                        <input
                            id="portal-email"
                            v-model="email"
                            type="email"
                            class="input input-sm num w-full"
                            placeholder="user@example.com" />
                    </div>
                </template>

                <div>
                    <label class="field-label" for="portal-password">密码</label>
                    <input
                        id="portal-password"
                        v-model="password"
                        type="password"
                        :autocomplete="mode === 'login' ? 'current-password' : 'new-password'"
                        class="input input-sm w-full"
                        :placeholder="mode === 'register' ? '至少 6 位字符' : '请输入密码'"
                        required />
                </div>

                <button
                    type="submit"
                    class="btn btn-primary btn-sm mt-1 h-9 min-h-9 w-full text-[13px]"
                    :disabled="submitting">
                    <span v-if="submitting" class="loading loading-spinner loading-xs" />
                    {{ allowRegister && mode === 'register' ? '注册并进入门户' : '登录前台门户' }}
                </button>
            </form>

            <div class="mt-5 flex items-center justify-between border-t border-base-300/60 pt-4 text-[11.5px]">
                <span class="text-base-content/55">管理员请从后台入口登录</span>
                <RouterLink to="/admin/login" class="font-medium text-primary hover:underline">
                    前往后台登录 →
                </RouterLink>
            </div>
        </div>
    </div>
</template>
