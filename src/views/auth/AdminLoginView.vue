<script setup lang="ts">
import { ref } from 'vue'
import { RouterLink, useRoute, useRouter } from 'vue-router'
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
    } finally {
        submitting.value = false
    }
}
</script>

<template>
    <div class="flex min-h-screen items-center justify-center px-4 py-10">
        <div class="panel rise w-full max-w-md px-6 py-7">
            <div class="flex items-center justify-between gap-2.5">
                <div class="flex items-center gap-2.5">
                    <svg viewBox="0 0 24 24" class="h-6 w-6 shrink-0" aria-hidden="true">
                        <defs>
                            <linearGradient
                                id="thorn-admin-mark"
                                x1="3.5"
                                y1="2.5"
                                x2="20.5"
                                y2="21.5"
                                gradientUnits="userSpaceOnUse">
                                <stop stop-color="#ffd79a" />
                                <stop offset="1" stop-color="#df7c1e" />
                            </linearGradient>
                        </defs>
                        <path d="M12 1.6 22.4 12 12 22.4 1.6 12Z" fill="url(#thorn-admin-mark)" />
                        <path d="M12 6.2 17.8 12 12 17.8 6.2 12Z" fill="#0c0f14" fill-opacity="0.62" />
                    </svg>
                    <div>
                        <h1 class="text-[16px] font-semibold tracking-tight">Thorn 管理后台</h1>
                        <p class="sub">仅管理员权限组（PBAC `admin:access`）可登录</p>
                    </div>
                </div>
                <span class="chip text-primary">PBAC</span>
            </div>

            <div
                v-if="error"
                class="mt-4 flex items-start gap-2 rounded-lg bg-error/10 px-3 py-2 text-[12px] text-error">
                <span class="dot dot-error mt-1.5" />
                <span>{{ error }}</span>
            </div>

            <form class="mt-5 flex flex-col gap-3.5" @submit.prevent="handleSubmit">
                <div>
                    <label class="field-label" for="admin-username">管理员用户名</label>
                    <input
                        id="admin-username"
                        v-model="username"
                        type="text"
                        autocomplete="username"
                        class="input input-sm num w-full"
                        placeholder="admin"
                        required />
                </div>

                <div>
                    <label class="field-label" for="admin-password">密码</label>
                    <input
                        id="admin-password"
                        v-model="password"
                        type="password"
                        autocomplete="current-password"
                        class="input input-sm w-full"
                        placeholder="请输入密码"
                        required />
                </div>

                <button
                    type="submit"
                    class="btn btn-primary btn-sm mt-1 h-9 min-h-9 w-full text-[13px]"
                    :disabled="submitting">
                    <span v-if="submitting" class="loading loading-spinner loading-xs" />
                    验证权限并进入后台
                </button>
            </form>

            <div class="mt-5 flex items-center justify-between border-t border-base-300/60 pt-4 text-[11.5px]">
                <span class="text-base-content/55">普通用户请使用前台门户</span>
                <RouterLink to="/login" class="font-medium text-base-content/80 hover:text-primary hover:underline">
                    ← 返回前台登录
                </RouterLink>
            </div>
        </div>
    </div>
</template>
