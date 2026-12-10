<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import FormField from '../../components/ui/FormField.vue'
import { getCachedAuthConfig, useAuth } from '../../composables/useAuth'
import { useToast } from '../../composables/useToast'
import { firstAllowedAdminPath } from '../../router'
import { authApi } from '../../shared/api/modules/auth'

const router = useRouter()
const { setup } = useAuth()
const { pushToast } = useToast()

const INPUT = 'input input-sm w-full text-[13px]'

const username = ref('admin')
const displayName = ref('')
const password = ref('')
const confirm = ref('')
const setupToken = ref('')
const showPassword = ref(false)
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
    if (u.length < 3 || u.length > 48) return '长度需在 3~48 个字符之间'
    if (!/^[a-z0-9_.-]+$/.test(u)) return '仅支持字母、数字、下划线、连字符和点号'
    return ''
})
const passwordError = computed(() => {
    if (password.value.length < minLen.value) return `至少 ${minLen.value} 个字符`
    if (password.value.length > 128) return '最多 128 个字符'
    return ''
})
const confirmError = computed(() => (confirm.value !== password.value ? '两次输入的密码不一致' : ''))
const tokenError = computed(() => (tokenRequired.value && !setupToken.value.trim() ? '请输入初始化令牌' : ''))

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
const STRENGTH_LABELS = ['', '弱', '一般', '良好', '强']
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
        pushToast('success', `管理员 ${res.user.username} 已创建，欢迎使用 Thorn`)
        void router.replace(firstAllowedAdminPath(res.user))
    } catch (err) {
        const msg = err instanceof Error ? err.message : String(err)
        error.value = msg
        // 别人抢先完成了初始化：直接去登录页
        if (msg.includes('已完成初始化')) {
            pushToast('info', msg)
            void router.replace({ name: 'admin-login' })
        }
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
                            id="thorn-setup-mark"
                            x1="3.5"
                            y1="2.5"
                            x2="20.5"
                            y2="21.5"
                            gradientUnits="userSpaceOnUse">
                            <stop stop-color="#ffd79a" />
                            <stop offset="1" stop-color="#df7c1e" />
                        </linearGradient>
                    </defs>
                    <path d="M12 1.6 22.4 12 12 22.4 1.6 12Z" fill="url(#thorn-setup-mark)" />
                    <path d="M12 6.2 17.8 12 12 17.8 6.2 12Z" fill="#0c0f14" fill-opacity="0.62" />
                </svg>
                <div>
                    <h1 class="text-[16px] font-semibold tracking-tight">欢迎使用 Thorn</h1>
                    <p class="sub">首次启动 · 创建管理员账户</p>
                </div>
            </div>

            <p
                class="mt-4 rounded-lg bg-base-content/[0.04] px-3 py-2.5 text-[12px] leading-relaxed text-base-content/70">
                面板还没有任何账户。这里创建的账户属于内置「管理员」权限组，拥有全部权限；创建后此页面将不再开放。
            </p>

            <div
                v-if="error"
                role="alert"
                class="mt-4 flex items-start gap-2 rounded-lg bg-error/10 px-3 py-2 text-[12px] text-error">
                <span class="dot dot-error mt-1.5" />
                <span>{{ error }}</span>
            </div>

            <form class="mt-5 flex flex-col gap-3.5" novalidate @submit.prevent="handleSubmit">
                <FormField
                    label="管理员用户名"
                    for="setup-username"
                    required
                    :error="show(usernameError)"
                    hint="小写字母、数字、_ - .，3~48 位">
                    <input
                        id="setup-username"
                        v-model="username"
                        type="text"
                        autocomplete="username"
                        autocapitalize="off"
                        spellcheck="false"
                        :class="[INPUT, 'num', show(usernameError) && 'border-error/70']" />
                </FormField>

                <FormField label="显示名称" for="setup-display" hint="可留空，默认 Administrator">
                    <input
                        id="setup-display"
                        v-model="displayName"
                        type="text"
                        autocomplete="name"
                        :class="INPUT"
                        placeholder="Administrator" />
                </FormField>

                <FormField label="密码" for="setup-password" required :error="show(passwordError)">
                    <template #aside>
                        <button
                            type="button"
                            class="text-[11px] text-base-content/55 hover:text-primary"
                            @click="showPassword = !showPassword">
                            {{ showPassword ? '隐藏' : '显示' }}
                        </button>
                    </template>
                    <input
                        id="setup-password"
                        v-model="password"
                        :type="showPassword ? 'text' : 'password'"
                        autocomplete="new-password"
                        :class="[INPUT, show(passwordError) && 'border-error/70']"
                        :placeholder="`至少 ${minLen} 个字符`" />
                    <div v-if="password" class="mt-1.5 flex items-center gap-2" aria-live="polite">
                        <div class="flex flex-1 gap-1">
                            <span
                                v-for="i in 4"
                                :key="i"
                                class="h-1 flex-1 rounded-full transition-colors"
                                :class="i <= strength ? STRENGTH_COLORS[strength] : 'bg-base-content/10'" />
                        </div>
                        <span class="w-6 text-right text-[11px] text-base-content/55">
                            {{ STRENGTH_LABELS[strength] }}
                        </span>
                    </div>
                </FormField>

                <FormField label="确认密码" for="setup-confirm" required :error="show(confirmError)">
                    <input
                        id="setup-confirm"
                        v-model="confirm"
                        :type="showPassword ? 'text' : 'password'"
                        autocomplete="new-password"
                        :class="[INPUT, show(confirmError) && 'border-error/70']"
                        placeholder="再输入一次" />
                </FormField>

                <FormField
                    v-if="tokenRequired"
                    label="初始化令牌"
                    for="setup-token"
                    required
                    :error="show(tokenError)"
                    hint="服务端环境变量 THORN_SETUP_TOKEN 的值">
                    <input
                        id="setup-token"
                        v-model="setupToken"
                        type="password"
                        autocomplete="off"
                        :class="[INPUT, 'num', show(tokenError) && 'border-error/70']" />
                </FormField>

                <button
                    type="submit"
                    class="btn btn-primary btn-sm mt-1 h-9 min-h-9 w-full text-[13px]"
                    :disabled="submitting">
                    <span v-if="submitting" class="loading loading-spinner loading-xs" />
                    创建管理员并进入后台
                </button>
            </form>

            <p class="mt-5 border-t border-base-300/60 pt-4 text-[11.5px] leading-relaxed text-base-content/55">
                请妥善保管密码。无人值守部署时，也可以用 THORN_ADMIN_USERNAME / THORN_ADMIN_PASSWORD
                环境变量在首次启动时预置管理员，跳过此页面。
            </p>
        </div>
    </div>
</template>
