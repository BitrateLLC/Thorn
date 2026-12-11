<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import AuthShell from '../../components/auth/AuthShell.vue'
import PasswordInput from '../../components/auth/PasswordInput.vue'
import FormField from '../../components/ui/FormField.vue'
import { getCachedAuthConfig, useAuth } from '../../composables/useAuth'
import { useToast } from '../../composables/useToast'
import { firstAllowedAdminPath } from '../../router'
import { authApi } from '../../shared/api/modules/auth'

const router = useRouter()
const { setup } = useAuth()
const { pushToast } = useToast()

const INPUT = 'input auth-input w-full'

const username = ref('admin')
const displayName = ref('')
const password = ref('')
const confirm = ref('')
const setupToken = ref('')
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
    <AuthShell
        variant="setup"
        title="创建管理员账户"
        subtitle="面板还没有任何账户。这里创建的账户属于内置「管理员」权限组，创建后此页面将不再开放。">
        <div
            v-if="error"
            role="alert"
            class="mt-6 flex items-start gap-2 rounded-xl bg-error/10 px-3.5 py-3 text-[13.5px] text-error">
            <span class="dot dot-error mt-1.5" />
            <span>{{ error }}</span>
        </div>

        <form class="mt-6 flex flex-col gap-4" novalidate @submit.prevent="handleSubmit">
            <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <FormField size="md" label="用户名" for="setup-username" required :error="show(usernameError)">
                    <input
                        id="setup-username"
                        v-model="username"
                        type="text"
                        autocomplete="username"
                        autocapitalize="off"
                        spellcheck="false"
                        :class="[INPUT, show(usernameError) && 'border-error/70']" />
                </FormField>
                <FormField size="md" label="显示名称" for="setup-display">
                    <input
                        id="setup-display"
                        v-model="displayName"
                        type="text"
                        autocomplete="name"
                        :class="INPUT"
                        placeholder="Administrator" />
                </FormField>
            </div>

            <FormField size="md" label="密码" for="setup-password" required :error="show(passwordError)">
                <PasswordInput
                    id="setup-password"
                    v-model="password"
                    autocomplete="new-password"
                    :placeholder="`至少 ${minLen} 个字符`"
                    :invalid="Boolean(show(passwordError))" />
                <div v-if="password" class="mt-2 flex items-center gap-2" aria-live="polite">
                    <div class="flex flex-1 gap-1">
                        <span
                            v-for="i in 4"
                            :key="i"
                            class="h-1 flex-1 rounded-full transition-colors"
                            :class="i <= strength ? STRENGTH_COLORS[strength] : 'bg-base-content/10'" />
                    </div>
                    <span class="w-10 text-right text-[11px] text-base-content/55">
                        {{ STRENGTH_LABELS[strength] }}
                    </span>
                </div>
            </FormField>

            <FormField size="md" label="确认密码" for="setup-confirm" required :error="show(confirmError)">
                <PasswordInput
                    id="setup-confirm"
                    v-model="confirm"
                    autocomplete="new-password"
                    placeholder="再输入一次"
                    :invalid="Boolean(show(confirmError))" />
            </FormField>

            <FormField
                size="md"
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
                    :class="[INPUT, show(tokenError) && 'border-error/70']" />
            </FormField>

            <button
                type="submit"
                class="btn btn-primary mt-2 h-11 min-h-11 w-full rounded-xl text-[15px]"
                :disabled="submitting">
                <span v-if="submitting" class="loading loading-spinner loading-xs" />
                创建管理员并进入后台
            </button>
        </form>

        <p class="mt-6 text-[11.5px] leading-relaxed text-base-content/50">
            无人值守部署时，也可以用 THORN_ADMIN_USERNAME / THORN_ADMIN_PASSWORD
            环境变量在首次启动时预置管理员，跳过此页面。
        </p>
    </AuthShell>
</template>
