<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import ModuleHeader from '../../layout/ModuleHeader.vue'
import { useI18n } from '@thorn/i18n'
import ExtendUsersModal from '../../components/users/ExtendUsersModal.vue'
import MoveUsersModal from '../../components/users/MoveUsersModal.vue'
import SetLimitsModal from '../../components/users/SetLimitsModal.vue'
import UserBalanceModal from '../../components/users/UserBalanceModal.vue'
import UserEditorModal from '../../components/users/UserEditorModal.vue'
import { useAuth } from '@thorn/shared/useAuth'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useToast } from '@thorn/ui/useToast'
import Select from '@thorn/ui/Select.vue'
import RowActions from '@thorn/ui/RowActions.vue'
import ProviderIcon from '@thorn/shared/auth/ProviderIcon.vue'
import type {
    CreateUserReq,
    PermissionGroupView,
    UpdateUserReq,
    UserLimits,
    UserSubscriptionView,
    UserView,
} from '@thorn/api/models'
import { iamApi } from '@thorn/api/iam'
import { type UserSigninView, signinApi } from '@thorn/api/signin'
import { subscriptionApi } from '@thorn/api/subscriptions'
import { findModule } from '../../constants/modules'
import { formatBytes, formatTimeAgo } from '@thorn/shared/utils/format'
import { toMbps } from '@thorn/shared/utils/limits'
import { subscriptionIssue } from '@thorn/shared/utils/plan'

const route = useRoute()
const router = useRouter()
const { user: currentUser, hasPermission, ensureAuthLoaded } = useAuth()
const { t } = useI18n()
const { pushToast } = useToast()
const { confirm } = useConfirm()

const children = computed(() =>
    (findModule('users')?.children ?? []).filter((c) => !c.permission || hasPermission(c.permission)),
)
const childId = computed(() => route.meta.child || 'list')

const users = ref<UserView[]>([])
const groups = ref<PermissionGroupView[]>([])
const balanceUser = ref<UserView | null>(null)
/** 每个用户最多一条订阅，按用户 ID 索引；没读到时为 null */
const subs = ref<Map<number, UserSubscriptionView> | null>(null)

/** 两步验证、Passkey 和绑定的第三方账户，按用户 ID 索引；没读到时为 null */
const signins = ref<Map<number, UserSigninView> | null>(null)
/** 接口里没有的用户就是什么都没设置 */
function signinOf(id: number): UserSigninView | null {
    if (!signins.value) return null
    return signins.value.get(id) ?? { user_id: id, totp_enabled: false, passkeys: 0, identities: [] }
}

/** 权限组筛选下拉选项 */
const groupFilterOptions = computed(() => [
    { value: 'all', label: '全部权限组' },
    ...groups.value.map((g) => ({ value: g.id, label: g.name })),
])

/** 套餐筛选只列出有人在用的套餐 */
const planFilterOptions = computed(() => {
    const plans = new Map<number, string>()
    for (const s of subs.value?.values() ?? []) {
        if (s.plan_id !== null) plans.set(s.plan_id, s.plan_name ?? `#${s.plan_id}`)
    }
    return [
        { value: 'all', label: '全部套餐' },
        { value: 'none', label: '未订阅' },
        ...[...plans].map(([value, label]) => ({ value, label })),
    ]
})

function subDetail(s: UserSubscriptionView): string {
    const expiry = s.expires_at ? `${new Date(s.expires_at * 1000).toLocaleDateString('zh-CN')} 到期` : '永久有效'
    const limit = s.traffic_limit_bytes ? formatBytes(s.traffic_limit_bytes) : '不限'
    return `${expiry} · ${formatBytes(s.used_up + s.used_down)} / ${limit}`
}

const loading = ref(false)
const saving = ref(false)

// Filters
const search = ref('')
const filterGroupId = ref<number | 'all'>('all')
const filterPlanId = ref<number | 'all' | 'none'>('all')

// Modals
const userModalOpen = ref(false)
const editingUser = ref<UserView | null>(null)

const canCreateUser = computed(() => hasPermission('users:create'))
const canUpdateUser = computed(() => hasPermission('users:update'))
const canDeleteUser = computed(() => hasPermission('users:delete'))
const canReadSubs = computed(() => hasPermission('orders:read'))
/** 改有效期、流量和限速要先知道谁有订阅 */
const canUpdateSubs = computed(() => canReadSubs.value && hasPermission('orders:update'))
const canBulk = computed(() => canUpdateUser.value || canDeleteUser.value || canUpdateSubs.value)

const filteredUsers = computed(() => {
    const q = search.value.trim().toLowerCase()
    return users.value.filter((u) => {
        if (filterGroupId.value !== 'all' && u.group_id !== filterGroupId.value) return false
        if (subs.value && filterPlanId.value !== 'all') {
            const sub = subs.value.get(u.id)
            if (filterPlanId.value === 'none' ? sub : sub?.plan_id !== filterPlanId.value) return false
        }
        if (!q) return true
        return (
            u.username.toLowerCase().includes(q) ||
            u.display_name.toLowerCase().includes(q) ||
            u.email.toLowerCase().includes(q) ||
            u.group_name.toLowerCase().includes(q)
        )
    })
})

// ---- 批量操作 ----
const checkedIds = ref(new Set<number>())
const moveModalOpen = ref(false)
const extendModalOpen = ref(false)
const limitsModalOpen = ref(false)
const bulkBusy = ref(false)

/** 当前筛选结果里能勾选的用户；不能停用、删除自己或改自己的权限组 */
const checkableUsers = computed(() => filteredUsers.value.filter((u) => u.id !== currentUser.value?.id))
/** 只算筛选结果里看得见的，避免带上被筛掉的人 */
const checkedUsers = computed(() => checkableUsers.value.filter((u) => checkedIds.value.has(u.id)))
const allChecked = computed(
    () => checkableUsers.value.length > 0 && checkedUsers.value.length === checkableUsers.value.length,
)

function toggleChecked(id: number) {
    const next = new Set(checkedIds.value)
    if (!next.delete(id)) next.add(id)
    checkedIds.value = next
}

function toggleAll() {
    checkedIds.value = new Set(allChecked.value ? [] : checkableUsers.value.map((u) => u.id))
}

/** 改完后保留勾选，方便接着做别的操作 */
function handleBulkDone() {
    moveModalOpen.value = false
    extendModalOpen.value = false
    limitsModalOpen.value = false
    void refreshAll()
}

const checkedSubs = computed(() => checkedUsers.value.filter((u) => subs.value?.has(u.id)))
/** 有到期时间、可以延长的；永久有效的不用延长 */
const extendable = computed(() => checkedSubs.value.filter((u) => subs.value?.get(u.id)?.expires_at))

const idsOf = (list: UserView[]) => list.map((u) => u.id)

/** 确认框里列出是哪些人，太多时只列前几个 */
function namesOf(list: UserView[]): string {
    const names = list.slice(0, 5).map((u) => u.username)
    return list.length > 5 ? `${names.join('、')} 等 ${list.length} 人` : names.join('、')
}

async function runBulk(run: () => Promise<string>) {
    if (bulkBusy.value) return
    bulkBusy.value = true
    try {
        pushToast('success', await run())
        handleBulkDone()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        bulkBusy.value = false
    }
}

async function bulkSetEnabled(enabled: boolean) {
    const targets = checkedUsers.value.filter((u) => u.enabled !== enabled)
    if (!enabled) {
        const ok = await confirm({
            title: `禁用 ${targets.length} 个用户？`,
            body: '他们会立即退出登录，节点也会断开。',
            details: [{ label: '用户', value: namesOf(targets) }],
            action: '禁用',
            danger: true,
        })
        if (!ok) return
    }
    await runBulk(async () => {
        const { changed } = await iamApi.setUsersEnabled({ user_ids: idsOf(targets), enabled })
        return `已${enabled ? '启用' : '禁用'} ${changed} 个用户`
    })
}

async function bulkResetTraffic() {
    const targets = checkedSubs.value
    const ok = await confirm({
        title: `重置 ${targets.length} 个用户的流量？`,
        body: '已用流量会清零，因流量用完而停用的订阅会恢复。',
        details: [{ label: '用户', value: namesOf(targets) }],
        action: '重置',
    })
    if (!ok) return
    await runBulk(async () => `已重置 ${(await subscriptionApi.resetTraffic(idsOf(targets))).reset} 个用户的流量`)
}

async function bulkDelete() {
    const targets = checkedUsers.value
    const admins = targets.filter((u) => u.group_is_admin)
    const ok = await confirm({
        title: `删除 ${targets.length} 个用户？`,
        body: '他们的订阅和工单会一起删除，无法恢复。订单会保留，未支付的自动取消。',
        details: [
            { label: '用户', value: namesOf(targets) },
            ...(admins.length ? [{ label: '其中管理员', value: namesOf(admins) }] : []),
        ],
        action: '删除',
        danger: true,
    })
    if (!ok) return
    await runBulk(async () => {
        const { deleted } = await iamApi.deleteUsers(idsOf(targets))
        checkedIds.value = new Set()
        return `已删除 ${deleted} 个用户`
    })
}

const bulkActions = computed(() =>
    [
        {
            label: '转移权限组',
            show: canUpdateUser.value,
            disabled: false,
            run: () => void (moveModalOpen.value = true),
        },
        {
            label: '延长有效期',
            show: canUpdateSubs.value,
            disabled: extendable.value.length === 0,
            run: () => void (extendModalOpen.value = true),
        },
        {
            label: '设置限速',
            show: canUpdateSubs.value,
            disabled: checkedSubs.value.length === 0,
            run: () => void (limitsModalOpen.value = true),
        },
        {
            label: '重置流量',
            show: canUpdateSubs.value,
            disabled: checkedSubs.value.length === 0,
            run: bulkResetTraffic,
        },
        {
            label: '启用',
            show: canUpdateUser.value,
            disabled: checkedUsers.value.every((u) => u.enabled),
            run: () => bulkSetEnabled(true),
        },
        {
            label: '禁用',
            show: canUpdateUser.value,
            disabled: checkedUsers.value.every((u) => !u.enabled),
            run: () => bulkSetEnabled(false),
        },
        { label: '删除', show: canDeleteUser.value, disabled: false, danger: true, run: bulkDelete },
    ].filter((a) => a.show),
)

async function refreshAll() {
    loading.value = true
    try {
        const canReadUsers = hasPermission('users:read')
        const canReadGroups =
            hasPermission('groups:read') || hasPermission('users:create') || hasPermission('users:update')
        const [uRes, gRes, sRes, iRes] = await Promise.allSettled([
            canReadUsers ? iamApi.listUsers() : Promise.resolve([] as UserView[]),
            canReadGroups ? iamApi.listGroups() : Promise.resolve([] as PermissionGroupView[]),
            canReadSubs.value ? subscriptionApi.listUserSubscriptions() : Promise.resolve(null),
            canReadUsers ? signinApi.listUserSignins() : Promise.resolve(null),
        ])
        const errors: string[] = []
        if (uRes.status === 'fulfilled') users.value = uRes.value
        else errors.push(uRes.reason instanceof Error ? uRes.reason.message : String(uRes.reason))
        if (gRes.status === 'fulfilled') groups.value = gRes.value
        else errors.push(gRes.reason instanceof Error ? gRes.reason.message : String(gRes.reason))
        if (sRes.status === 'fulfilled') subs.value = sRes.value && new Map(sRes.value.map((s) => [s.user_id, s]))
        else errors.push(sRes.reason instanceof Error ? sRes.reason.message : String(sRes.reason))
        if (iRes.status === 'fulfilled') signins.value = iRes.value && new Map(iRes.value.map((s) => [s.user_id, s]))
        else errors.push(iRes.reason instanceof Error ? iRes.reason.message : String(iRes.reason))

        if (errors.length > 0) {
            pushToast('error', `加载用户数据失败: ${errors[0]}`)
        }
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        loading.value = false
    }
}

function openCreateUser() {
    editingUser.value = null
    userModalOpen.value = true
}

function openEditUser(u: UserView) {
    editingUser.value = u
    userModalOpen.value = true
}

async function handleCreateUser(payload: CreateUserReq) {
    saving.value = true
    try {
        await iamApi.createUser(payload)
        pushToast('success', `已创建用户 ${payload.username}`)
        userModalOpen.value = false
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        saving.value = false
    }
}

async function handleUpdateUser(id: number, payload: UpdateUserReq, limits: UserLimits | null) {
    saving.value = true
    try {
        await iamApi.updateUser(id, payload)
        if (limits) await subscriptionApi.setLimits([id], limits)
        pushToast('success', `已更新用户 ${payload.display_name}`)
        userModalOpen.value = false
        if (id === currentUser.value?.id) {
            await ensureAuthLoaded(true)
        }
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        saving.value = false
    }
}

async function handleDeleteUser(u: UserView) {
    const ok = await confirm({
        title: `删除用户「${u.display_name}」？`,
        body: '订阅和工单会一起删除，无法恢复。订单会保留，未支付的自动取消。',
        details: [{ label: '用户名', value: u.username }],
        action: '删除',
        danger: true,
    })
    if (!ok) return
    try {
        await iamApi.deleteUser(u.id)
        pushToast('info', `已删除用户 ${u.username}`)
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

/** 用户的手机和恢复码都丢了时，由管理员关掉这个账户的两步验证 */
async function handleResetTotp(u: UserView) {
    const ok = await confirm({
        title: `关闭「${u.display_name}」的两步验证？`,
        body: '关闭后只用密码就能登录，之后可以重新开启。',
        details: [{ label: '用户名', value: u.username }],
        action: '关闭两步验证',
        danger: true,
    })
    if (!ok) return
    try {
        await signinApi.resetUserTotp(u.id)
        pushToast('info', `已关闭 ${u.username} 的两步验证`)
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

onMounted(() => {
    void refreshAll()
})
</script>

<template>
    <div class="flex min-h-full flex-col">
        <ModuleHeader :title="t('nav.users')">
            <template #actions>
                <button
                    class="flex h-9 items-center gap-1.5 rounded-md px-3 text-[12.5px] text-base-content/70 transition-colors hover:bg-base-300/60 hover:text-base-content disabled:opacity-40"
                    :disabled="loading"
                    @click="refreshAll">
                    <svg
                        viewBox="0 0 24 24"
                        class="h-4 w-4"
                        :class="{ 'animate-spin': loading }"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.7"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        aria-hidden="true">
                        <path d="M21 12a9 9 0 1 1-3.2-6.9" />
                        <path d="M21 3v6h-6" />
                    </svg>
                    刷新
                </button>
            </template>
        </ModuleHeader>

        <!-- 窄屏子页切换 -->
        <div class="page-shell pt-4 md:hidden">
            <div class="glass-soft flex gap-1 rounded-lg p-1">
                <button
                    v-for="c in children"
                    :key="c.id"
                    type="button"
                    class="flex-1 rounded-md py-1.5 text-[13px] transition-colors"
                    :class="
                        childId === c.id
                            ? 'bg-base-content/[0.08] text-base-content'
                            : 'text-base-content/60 hover:text-base-content'
                    "
                    @click="router.push(c.path)">
                    {{ t(c.label) }}
                </button>
            </div>
        </div>

        <main class="page-shell flex flex-1 flex-col gap-4 pt-4 pb-5">
            <section class="panel rise overflow-hidden">
                <!-- 勾选后换成批量操作，高度不变，表格不会跳动 -->
                <div
                    v-if="checkedUsers.length > 0"
                    class="flex flex-wrap items-center gap-2 border-b border-base-300/60 bg-primary/[0.04] px-4 py-3">
                    <span class="mr-1.5 text-[13.5px] font-medium">已选 {{ checkedUsers.length }} 个用户</span>
                    <button
                        v-for="a in bulkActions"
                        :key="a.label"
                        type="button"
                        class="btn btn-sm h-9 min-h-9 border-base-300 bg-base-100 px-3 text-[13px] font-normal shadow-none"
                        :class="a.danger ? 'text-error hover:border-error/40 hover:bg-error/10' : 'hover:bg-base-200'"
                        :disabled="a.disabled || bulkBusy"
                        @click="a.run">
                        {{ a.label }}
                    </button>
                    <button type="button" class="act ml-auto !text-[13px]" @click="checkedIds = new Set()">
                        取消选择
                    </button>
                </div>
                <div v-else class="flex flex-wrap items-center gap-2.5 border-b border-base-300/60 px-4 py-3">
                    <input
                        v-model="search"
                        type="text"
                        class="input input-sm h-9 text-[13.5px] w-48 sm:w-60"
                        placeholder="搜索用户名 / 名称 / 邮箱" />
                    <Select v-model="filterGroupId" size="md" class="w-48" :options="groupFilterOptions" />
                    <Select v-if="subs" v-model="filterPlanId" size="md" class="w-48" :options="planFilterOptions" />
                    <button
                        v-if="canCreateUser"
                        type="button"
                        class="btn btn-primary btn-sm ml-auto h-9 min-h-9 px-3.5 text-[13.5px]"
                        @click="openCreateUser">
                        + 新建用户
                    </button>
                </div>

                <div class="overflow-x-auto">
                    <table class="w-full text-[14px]">
                        <thead>
                            <tr>
                                <th v-if="canBulk" class="th w-10 !pr-0">
                                    <input
                                        type="checkbox"
                                        class="checkbox checkbox-xs checkbox-primary block"
                                        aria-label="全选"
                                        :checked="allChecked"
                                        :indeterminate="checkedUsers.length > 0 && !allChecked"
                                        :disabled="checkableUsers.length === 0"
                                        @change="toggleAll" />
                                </th>
                                <th class="th">用户</th>
                                <th class="th">所属权限组</th>
                                <th v-if="canReadSubs" class="th">订阅套餐</th>
                                <th class="th">登录安全</th>
                                <th class="th">状态</th>
                                <th class="th">最近登录</th>
                                <th class="th">备注</th>
                                <th class="th w-16 text-right">操作</th>
                            </tr>
                        </thead>
                        <tbody>
                            <tr
                                v-for="u in filteredUsers"
                                :key="u.id"
                                class="border-b border-base-300/50 transition-colors last:border-0 hover:bg-base-200/40">
                                <td v-if="canBulk" class="td w-10 !pr-0">
                                    <input
                                        type="checkbox"
                                        class="checkbox checkbox-xs checkbox-primary block"
                                        :aria-label="`选择 ${u.username}`"
                                        :checked="checkedIds.has(u.id)"
                                        :disabled="u.id === currentUser?.id"
                                        @change="toggleChecked(u.id)" />
                                </td>
                                <td class="td">
                                    <div class="flex items-center gap-2.5">
                                        <span
                                            class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-[13px] font-semibold"
                                            :class="
                                                u.enabled
                                                    ? 'bg-primary/15 text-primary'
                                                    : 'bg-base-200 text-base-content/50'
                                            ">
                                            {{ (u.display_name || u.username).slice(0, 1).toUpperCase() }}
                                        </span>
                                        <div class="min-w-0">
                                            <div class="text-[14.5px] font-medium leading-tight">
                                                {{ u.display_name }}
                                            </div>
                                            <div class="num mt-0.5 truncate text-[13px] text-base-content/50">
                                                {{ u.username }}
                                                <span v-if="u.email">· {{ u.email }}</span>
                                                <span v-if="u.email_verified" class="text-success" title="邮箱已验证">
                                                    ✓
                                                </span>
                                            </div>
                                        </div>
                                    </div>
                                </td>
                                <td class="td whitespace-nowrap">
                                    <div class="flex items-center gap-1.5">
                                        <span class="text-[14px]">{{ u.group_name }}</span>
                                        <span
                                            class="inline-flex items-center rounded px-1.5 py-0.5 text-[12.5px] font-medium"
                                            :class="
                                                u.group_is_admin
                                                    ? 'bg-primary/10 text-primary'
                                                    : 'bg-base-200 text-base-content/55'
                                            ">
                                            {{ u.group_is_admin ? '管理员组' : '普通组' }}
                                        </span>
                                    </div>
                                </td>
                                <td v-if="canReadSubs" class="td whitespace-nowrap">
                                    <template v-for="s in [subs?.get(u.id)]" :key="s?.id">
                                        <template v-if="s">
                                            <div class="flex items-center gap-1.5">
                                                <span class="text-[14px]">{{ s.plan_name ?? '未绑定套餐' }}</span>
                                                <span
                                                    v-if="!s.effective_active"
                                                    class="inline-flex items-center rounded bg-error/10 px-1.5 py-0.5 text-[12.5px] font-medium text-error">
                                                    {{ subscriptionIssue(s) }}
                                                </span>
                                                <span
                                                    v-if="s.own_speed_limit_bps !== null"
                                                    class="num inline-flex items-center rounded bg-base-200 px-1.5 py-0.5 text-[12.5px] font-medium text-base-content/55">
                                                    {{
                                                        s.own_speed_limit_bps
                                                            ? `限速 ${toMbps(s.own_speed_limit_bps)} Mbps`
                                                            : '不限速'
                                                    }}
                                                </span>
                                            </div>
                                            <div class="num text-[13px] text-base-content/50">{{ subDetail(s) }}</div>
                                        </template>
                                        <span v-else class="text-[13px] text-base-content/50">
                                            {{ subs ? '未订阅' : '—' }}
                                        </span>
                                    </template>
                                </td>
                                <td class="td whitespace-nowrap">
                                    <template v-for="s in [signinOf(u.id)]" :key="s?.user_id">
                                        <div
                                            v-if="s && (s.totp_enabled || s.passkeys || s.identities.length)"
                                            class="flex items-center gap-1.5 text-base-content/70">
                                            <span
                                                v-if="s.totp_enabled"
                                                class="inline-flex items-center rounded bg-success/10 px-1.5 py-0.5 text-[12.5px] font-medium text-success">
                                                两步验证
                                            </span>
                                            <span
                                                v-if="s.passkeys"
                                                class="inline-flex items-center rounded bg-base-200 px-1.5 py-0.5 text-[12.5px] font-medium text-base-content/55">
                                                Passkey
                                            </span>
                                            <span
                                                v-for="i in s.identities"
                                                :key="i.id"
                                                :title="[i.provider_name || i.provider, i.display_name].filter(Boolean).join(' · ')">
                                                <ProviderIcon :kind="i.kind" />
                                            </span>
                                        </div>
                                        <span v-else class="text-[13px] text-base-content/50">—</span>
                                    </template>
                                </td>
                                <td class="td">
                                    <span
                                        class="inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-[13px] font-medium whitespace-nowrap"
                                        :class="u.enabled ? 'bg-success/10 text-success' : 'bg-error/10 text-error'">
                                        <span
                                            class="dot !h-1.5 !w-1.5"
                                            :class="u.enabled ? 'bg-success' : 'bg-error'" />
                                        {{ u.enabled ? '启用' : '禁用' }}
                                    </span>
                                </td>
                                <td class="td">
                                    <div class="text-[14px]">{{ formatTimeAgo(u.last_login_at) }}</div>
                                    <div v-if="u.last_login_ip" class="num text-[13px] text-base-content/45">
                                        {{ u.last_login_ip }}
                                    </div>
                                </td>
                                <td class="td max-w-[220px] truncate text-[13px] text-base-content/60">
                                    {{ u.remark || '—' }}
                                </td>
                                <td class="td text-right whitespace-nowrap">
                                    <RowActions
                                        :items="[
                                            { label: '编辑', hidden: !canUpdateUser, onSelect: () => openEditUser(u) },
                                            {
                                                label: '余额',
                                                hidden: !hasPermission('orders:read'),
                                                onSelect: () => (balanceUser = u),
                                            },
                                            {
                                                label: '重置两步验证',
                                                hidden: !canUpdateUser || signinOf(u.id)?.totp_enabled === false,
                                                onSelect: () => handleResetTotp(u),
                                            },
                                            {
                                                label: '删除',
                                                danger: true,
                                                hidden: !canDeleteUser,
                                                onSelect: () => handleDeleteUser(u),
                                            },
                                        ]" />
                                </td>
                            </tr>
                        </tbody>
                    </table>
                </div>
            </section>
        </main>

        <UserBalanceModal :user="balanceUser" @close="balanceUser = null" />
        <MoveUsersModal
            :open="moveModalOpen"
            :users="checkedUsers"
            :groups="groups"
            @close="moveModalOpen = false"
            @moved="handleBulkDone" />

        <ExtendUsersModal
            :open="extendModalOpen"
            :users="extendable"
            @close="extendModalOpen = false"
            @extended="handleBulkDone" />

        <SetLimitsModal
            :open="limitsModalOpen"
            :users="checkedSubs"
            @close="limitsModalOpen = false"
            @saved="handleBulkDone" />

        <UserEditorModal
            :open="userModalOpen"
            :editing="editingUser"
            :signin="editingUser && signinOf(editingUser.id)"
            :sub="(canUpdateSubs && editingUser && subs?.get(editingUser.id)) || null"
            :groups="groups"
            :saving="saving"
            @close="userModalOpen = false"
            @create="handleCreateUser"
            @update="handleUpdateUser" />
    </div>
</template>
