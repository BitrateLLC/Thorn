<script setup lang="ts">
import { computed, ref } from 'vue'
import { useAuth } from '../../composables/useAuth'
import { useToast } from '../../composables/useToast'
import { formatTimeAgo } from '../../shared/utils/format'
import PasswordInput from '../auth/PasswordInput.vue'
import ModalShell from '../layout/ModalShell.vue'
import FormField from '../ui/FormField.vue'

const MIN_PASSWORD = 6

const { user, updateProfile } = useAuth()
const { pushToast } = useToast()

const dialog = ref<'profile' | 'password' | null>(null)
const saving = ref(false)
const attempted = ref(false)
/** 服务端返回的错误，显示在表单里而不是一闪而过的提示 */
const serverError = ref('')

const displayName = ref('')
const email = ref('')
const currentPassword = ref('')
const newPassword = ref('')
const confirmPassword = ref('')

const rows = computed(() => [
    { label: '显示名称', value: user.value?.display_name },
    { label: '邮箱', value: user.value?.email || '未填写' },
    { label: '登录账号', value: user.value?.username },
    { label: '用户组', value: user.value?.group_name },
    { label: '最近登录', value: user.value?.last_login_at ? formatTimeAgo(user.value.last_login_at) : '—' },
])

const nameError = computed(() => (displayName.value.trim() ? '' : '请输入显示名称'))
const currentError = computed(() => (currentPassword.value ? '' : '请输入当前密码'))
const newError = computed(() => {
    if (newPassword.value.trim().length < MIN_PASSWORD) return `至少 ${MIN_PASSWORD} 个字符`
    return newPassword.value === currentPassword.value ? '新密码不能和当前密码相同' : ''
})
const confirmError = computed(() => (confirmPassword.value === newPassword.value ? '' : '两次输入的密码不一致'))
const shown = (msg: string) => (attempted.value ? msg : '')

function open(which: 'profile' | 'password') {
    displayName.value = user.value?.display_name ?? ''
    email.value = user.value?.email ?? ''
    currentPassword.value = ''
    newPassword.value = ''
    confirmPassword.value = ''
    attempted.value = false
    serverError.value = ''
    dialog.value = which
}

function close() {
    if (!saving.value) dialog.value = null
}

async function save(payload: Parameters<typeof updateProfile>[0], done: string) {
    saving.value = true
    serverError.value = ''
    try {
        await updateProfile(payload)
        dialog.value = null
        pushToast('success', done)
    } catch (err) {
        serverError.value = err instanceof Error ? err.message : String(err)
    } finally {
        saving.value = false
    }
}

function saveProfile() {
    attempted.value = true
    if (nameError.value) return
    void save({ display_name: displayName.value.trim(), email: email.value.trim() }, '个人资料已更新')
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
        '密码已修改',
    )
}
</script>

<template>
    <div class="flex flex-col gap-5">
        <section class="portal-card">
            <div class="portal-card-head">
                <h2 class="portal-card-title">个人资料</h2>
                <button type="button" class="portal-btn-ghost -mr-3" @click="open('profile')">编辑资料</button>
            </div>
            <dl class="divide-y divide-base-300/50 px-6 py-1.5">
                <div v-for="r in rows" :key="r.label" class="flex items-baseline gap-6 py-3.5 text-[14.5px]">
                    <dt class="w-20 shrink-0 text-base-content/60">{{ r.label }}</dt>
                    <dd class="num min-w-0 flex-1 truncate" :title="r.value ?? ''">{{ r.value ?? '—' }}</dd>
                </div>
            </dl>
        </section>

        <section class="portal-card flex flex-wrap items-center gap-4 px-6 py-5">
            <div class="min-w-0 flex-1 basis-60">
                <h2 class="portal-card-title">登录密码</h2>
                <p class="portal-card-sub">修改后，其他设备需要用新密码重新登录。</p>
            </div>
            <button type="button" class="portal-btn-outline" @click="open('password')">修改密码</button>
        </section>

        <ModalShell
            :open="dialog === 'profile'"
            title="编辑资料"
            width="max-w-md"
            body-class="px-5 py-5"
            @close="close">
            <form id="portal-profile-form" class="flex flex-col gap-4" novalidate @submit.prevent="saveProfile">
                <FormField size="md" label="显示名称" for="prof-name" :error="shown(nameError)">
                    <input
                        id="prof-name"
                        data-autofocus
                        v-model="displayName"
                        type="text"
                        autocomplete="nickname"
                        class="input auth-input w-full" />
                </FormField>
                <FormField size="md" label="邮箱" for="prof-email">
                    <input
                        id="prof-email"
                        v-model="email"
                        type="email"
                        autocomplete="email"
                        class="input auth-input w-full"
                        placeholder="you@example.com" />
                </FormField>
                <p v-if="serverError" role="alert" class="text-[13.5px] text-error">{{ serverError }}</p>
            </form>
            <template #footer>
                <button type="button" class="portal-btn-ghost" @click="close">取消</button>
                <button
                    type="submit"
                    form="portal-profile-form"
                    class="portal-btn-primary !h-10 !shadow-none"
                    :disabled="saving">
                    <span v-if="saving" class="loading loading-spinner loading-xs" />
                    保存
                </button>
            </template>
        </ModalShell>

        <ModalShell
            :open="dialog === 'password'"
            title="修改密码"
            width="max-w-md"
            body-class="px-5 py-5"
            @close="close">
            <form id="portal-password-form" class="flex flex-col gap-4" novalidate @submit.prevent="savePassword">
                <!-- 让密码管理器知道要更新哪个账号 -->
                <input type="text" class="hidden" autocomplete="username" :value="user?.username" readonly />
                <FormField size="md" label="当前密码" for="prof-cur-pw" :error="shown(currentError)">
                    <PasswordInput
                        id="prof-cur-pw"
                        autofocus
                        v-model="currentPassword"
                        :invalid="!!shown(currentError)" />
                </FormField>
                <FormField size="md" label="新密码" for="prof-new-pw" :error="shown(newError)">
                    <PasswordInput
                        id="prof-new-pw"
                        v-model="newPassword"
                        autocomplete="new-password"
                        :placeholder="`至少 ${MIN_PASSWORD} 个字符`"
                        :invalid="!!shown(newError)" />
                </FormField>
                <FormField size="md" label="再次输入新密码" for="prof-confirm-pw" :error="shown(confirmError)">
                    <PasswordInput
                        id="prof-confirm-pw"
                        v-model="confirmPassword"
                        autocomplete="new-password"
                        :invalid="!!shown(confirmError)" />
                </FormField>
                <p v-if="serverError" role="alert" class="text-[13.5px] text-error">{{ serverError }}</p>
            </form>
            <template #footer>
                <button type="button" class="portal-btn-ghost" @click="close">取消</button>
                <button
                    type="submit"
                    form="portal-password-form"
                    class="portal-btn-primary !h-10 !shadow-none"
                    :disabled="saving">
                    <span v-if="saving" class="loading loading-spinner loading-xs" />
                    修改密码
                </button>
            </template>
        </ModalShell>
    </div>
</template>
