<script setup lang="ts">
import { useToast } from '../../composables/useToast'
import { computed, ref, watch } from 'vue'
import type {
    CreateUserReq,
    PermissionGroupView,
    UpdateUserReq,
    UserLimits,
    UserSubscriptionView,
    UserView,
} from '../../shared/api/models'
import type { UserSigninView } from '../../shared/api/modules/signin'
import { type LimitChoice, limitValid, limitValue, MBPS, ownLimits } from '../../shared/utils/limits'
import ModalShell from '../layout/ModalShell.vue'
import Select from '../ui/Select.vue'
import LimitField from './LimitField.vue'
import UserAccountInfo from './UserAccountInfo.vue'

const { pushToast } = useToast()

const props = defineProps<{
    open: boolean
    editing: UserView | null
    /** 正在编辑的用户的登录方式；没读到时为 null，不显示 */
    signin: UserSigninView | null
    /** 正在编辑的用户的订阅；没有订阅或没有权限修改时为 null，不显示限速 */
    sub: UserSubscriptionView | null
    groups: PermissionGroupView[]
    saving: boolean
}>()

const emit = defineEmits<{
    (e: 'close'): void
    (e: 'create', payload: CreateUserReq): void
    /** 限速和设备数没改时 limits 为 null */
    (e: 'update', id: number, payload: UpdateUserReq, limits: UserLimits | null): void
}>()

const username = ref('')
const displayName = ref('')
const email = ref('')
const password = ref('')
const groupId = ref<number>(0)

const groupOptions = computed(() =>
    props.groups.map((g) => ({ value: g.id, label: `${g.name}（${g.is_admin ? '管理员组' : '普通组'}）` })),
)
/** 邮箱改了还没保存时，验证状态说的不是输入框里的这个，不显示 */
const savedEmail = computed(() => Boolean(props.editing?.email) && email.value.trim() === props.editing?.email)
const enabled = ref(true)
const remark = ref('')
const limits = ref<{ speed: LimitChoice; devices: LimitChoice } | null>(null)

watch(
    () => [props.open, props.editing] as const,
    ([isOpen, item]) => {
        if (!isOpen) return
        if (item) {
            username.value = item.username
            displayName.value = item.display_name
            email.value = item.email
            password.value = ''
            groupId.value = item.group_id
            enabled.value = item.enabled
            remark.value = item.remark
            limits.value = props.sub && ownLimits(props.sub)
        } else {
            username.value = ''
            displayName.value = ''
            email.value = ''
            password.value = ''
            groupId.value = props.groups.find((g) => g.register_default)?.id ?? 0
            enabled.value = true
            remark.value = ''
            limits.value = null
        }
    },
    { immediate: true },
)

watch(
    () => props.groups,
    (list) => {
        if (props.open && !props.editing && groupId.value === 0 && list.length > 0) {
            groupId.value = list.find((g) => g.register_default)?.id ?? 0
        }
    },
)

function changedLimits(): UserLimits | null {
    if (!limits.value || !props.sub) return null
    if (JSON.stringify(limits.value) === JSON.stringify(ownLimits(props.sub))) return null
    return {
        speed_limit_bps: limitValue(limits.value.speed, MBPS),
        device_limit: limitValue(limits.value.devices, 1),
    }
}

function submit() {
    if (!groupId.value) {
        pushToast('error', '请选择所属权限组')
        return
    }
    if (props.editing) {
        if (!displayName.value.trim()) {
            pushToast('error', '请输入显示名称')
            return
        }
        if (password.value && password.value.length < 6) {
            pushToast('error', '重置密码至少需要 6 位字符')
            return
        }
        if (limits.value && !(limitValid(limits.value.speed, MBPS) && limitValid(limits.value.devices, 1))) {
            pushToast('error', '自定义的限速和设备数要大于 0')
            return
        }
        const payload: UpdateUserReq = {
            display_name: displayName.value.trim(),
            email: email.value.trim(),
            group_id: groupId.value,
            enabled: enabled.value,
            remark: remark.value.trim(),
            password: password.value.trim() || undefined,
        }
        emit('update', props.editing.id, payload, changedLimits())
        return
    }

    if (!username.value.trim()) {
        pushToast('error', '请输入用户名')
        return
    }
    if (password.value.length < 6) {
        pushToast('error', '初始密码至少需要 6 位字符')
        return
    }
    emit('create', {
        username: username.value.trim(),
        display_name: displayName.value.trim() || username.value.trim(),
        email: email.value.trim(),
        password: password.value,
        group_id: groupId.value,
        enabled: enabled.value,
        remark: remark.value.trim(),
    })
}
</script>

<template>
    <ModalShell
        :open="open"
        :title="editing ? `编辑用户 · ${editing.username}` : '创建用户'"
        width="max-w-lg"
        @close="emit('close')">
        <form id="user-editor-form" class="flex flex-col gap-3.5" @submit.prevent="submit">
            <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div>
                    <label class="field-label" for="u-username">用户名</label>
                    <input
                        id="u-username"
                        v-model="username"
                        type="text"
                        class="input input-sm num w-full"
                        placeholder="alice"
                        :disabled="Boolean(editing)"
                        required />
                </div>
                <div>
                    <label class="field-label" for="u-display">显示名称</label>
                    <input
                        id="u-display"
                        v-model="displayName"
                        type="text"
                        class="input input-sm w-full"
                        placeholder="Alice" />
                </div>
            </div>

            <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div>
                    <label class="field-label">所属权限组</label>
                    <Select v-model="groupId" :options="groupOptions" placeholder="选择权限组" class="w-full" />
                </div>
                <div>
                    <div class="flex items-baseline justify-between gap-2">
                        <label class="field-label" for="u-email">邮箱</label>
                        <span
                            v-if="editing && savedEmail"
                            class="text-[12px]"
                            :class="editing.email_verified ? 'text-success' : 'text-base-content/45'">
                            {{ editing.email_verified ? '已验证' : '未验证' }}
                        </span>
                    </div>
                    <input
                        id="u-email"
                        v-model="email"
                        type="email"
                        class="input input-sm num w-full"
                        placeholder="可选" />
                </div>
            </div>

            <div>
                <label class="field-label" for="u-password">
                    {{ editing ? '重置密码（留空则不修改）' : '初始密码' }}
                </label>
                <input
                    id="u-password"
                    v-model="password"
                    type="password"
                    autocomplete="new-password"
                    class="input input-sm w-full"
                    :placeholder="editing ? '留空保持原密码' : '至少 6 位字符'"
                    :required="!editing" />
            </div>

            <div v-if="limits" class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <LimitField v-model="limits.speed" label="限速" unit="Mbps" step="any" />
                <LimitField v-model="limits.devices" label="同时在线" unit="台" step="1" />
            </div>

            <div>
                <label class="field-label" for="u-remark">备注</label>
                <input
                    id="u-remark"
                    v-model="remark"
                    type="text"
                    class="input input-sm w-full"
                    placeholder="部门 / 用途说明，可选" />
            </div>

            <label class="flex cursor-pointer items-center gap-2.5 pt-1">
                <input v-model="enabled" type="checkbox" class="checkbox checkbox-xs checkbox-primary" />
                <span class="text-[12.5px]">启用该用户账户</span>
            </label>

            <UserAccountInfo v-if="editing && signin" :user="editing" :signin="signin" />
        </form>

        <template #footer>
            <button class="btn btn-ghost btn-sm h-8 min-h-8 px-3 text-[12px] font-normal" @click="emit('close')">
                取消
            </button>
            <button
                type="submit"
                form="user-editor-form"
                class="btn btn-primary btn-sm h-8 min-h-8 px-3.5 text-[12px]"
                :disabled="saving">
                <span v-if="saving" class="loading loading-spinner loading-xs" />
                {{ editing ? '保存修改' : '创建用户' }}
            </button>
        </template>
    </ModalShell>
</template>
