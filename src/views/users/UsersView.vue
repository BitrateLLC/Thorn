<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import ModuleHeader from '../../components/layout/ModuleHeader.vue'
import { useI18n } from '../../i18n'
import GroupEditorModal from '../../components/users/GroupEditorModal.vue'
import PermissionCreateModal from '../../components/users/PermissionCreateModal.vue'
import UserEditorModal from '../../components/users/UserEditorModal.vue'
import { useAuth } from '../../composables/useAuth'
import { useToast } from '../../composables/useToast'
import { useDataTable } from '../../composables/useDataTable'
import TablePagination from '../../components/common/TablePagination.vue'
import Select from '../../components/ui/Select.vue'
import type {
    CreateGroupReq,
    CreatePermissionReq,
    CreateUserReq,
    EvalDecisionView,
    PermissionGroupView,
    PermissionView,
    UpdateGroupReq,
    UpdateUserReq,
    UserView,
} from '../../shared/api/models'
import { iamApi } from '../../shared/api/modules/iam'
import { findModule } from '../../shared/constants/modules'
import { formatTimeAgo } from '../../shared/utils/format'

const route = useRoute()
const router = useRouter()
const { user: currentUser, hasPermission, ensureAuthLoaded } = useAuth()
const { t } = useI18n()
const { pushToast } = useToast()

const children = computed(() =>
    (findModule('users')?.children ?? []).filter((c) => !c.permission || hasPermission(c.permission)),
)
const childId = computed(() => route.meta.child || 'list')

/** 页面标题跟随当前二级页面 */
const pageTitle = computed(() => {
    const current = children.value.find((c) => c.id === childId.value)
    return current ? t(current.label) : t('nav.system')
})

const users = ref<UserView[]>([])
const groups = ref<PermissionGroupView[]>([])
const permissions = ref<PermissionView[]>([])

/** 权限组筛选下拉选项 */
const groupFilterOptions = computed(() => [
    { value: 'all', label: '全部权限组' },
    ...groups.value.map((g) => ({ value: g.id, label: g.name })),
])

// 原子权限目录表格：排序 + 分页
const {
    table: permTable,
    rows: permRows,
    total: permTotal,
    pageIndex: permPageIndex,
    pageCount: permPageCount,
    pageSize: permPageSize,
    toggleSort: permToggleSort,
    sortDir: permSortDir,
} = useDataTable<PermissionView>({
    data: () => permissions.value,
    columns: [
        { id: 'code', accessorFn: (p) => p.code },
        { id: 'name', accessorFn: (p) => p.name },
        { id: 'resource', accessorFn: (p) => `${p.resource}:${p.action}` },
        { id: 'category', accessorFn: (p) => p.category },
        { id: 'actions' },
    ],
    pageSize: 20,
})
const loading = ref(false)
const saving = ref(false)

// Filters
const search = ref('')
const filterGroupId = ref<number | 'all'>('all')

// Modals
const userModalOpen = ref(false)
const editingUser = ref<UserView | null>(null)
const groupModalOpen = ref(false)
const editingGroup = ref<PermissionGroupView | null>(null)
const permModalOpen = ref(false)

// PBAC Simulator
const simMode = ref<'user' | 'group'>('user')
const simUserId = ref<number>(0)
const simGroupId = ref<number>(0)
const simAction = ref('admin:access')
const simResource = ref('admin')
const simScope = ref('admin')
const simRegion = ref('')
const simResourceId = ref('')
const simClientIp = ref('')
const simResult = ref<EvalDecisionView | null>(null)
const simRunning = ref(false)

const canWriteUsers = computed(() => hasPermission('users:write'))
const canWriteGroups = computed(() => hasPermission('groups:write'))

const filteredUsers = computed(() => {
    const q = search.value.trim().toLowerCase()
    return users.value.filter((u) => {
        if (filterGroupId.value !== 'all' && u.group_id !== filterGroupId.value) return false
        if (!q) return true
        return (
            u.username.toLowerCase().includes(q) ||
            u.display_name.toLowerCase().includes(q) ||
            u.email.toLowerCase().includes(q) ||
            u.group_name.toLowerCase().includes(q)
        )
    })
})

async function refreshAll() {
    loading.value = true
    try {
        const canReadUsers = hasPermission('users:read')
        const canReadGroups = hasPermission('groups:read') || hasPermission('users:write')
        const canReadPerms = hasPermission('groups:read')
        const [uRes, gRes, pRes] = await Promise.allSettled([
            canReadUsers ? iamApi.listUsers() : Promise.resolve([] as UserView[]),
            canReadGroups ? iamApi.listGroups() : Promise.resolve([] as PermissionGroupView[]),
            canReadPerms ? iamApi.listPermissions() : Promise.resolve([] as PermissionView[]),
        ])
        const errors: string[] = []
        if (uRes.status === 'fulfilled') users.value = uRes.value
        else errors.push(uRes.reason instanceof Error ? uRes.reason.message : String(uRes.reason))
        if (gRes.status === 'fulfilled') groups.value = gRes.value
        else errors.push(gRes.reason instanceof Error ? gRes.reason.message : String(gRes.reason))
        if (pRes.status === 'fulfilled') permissions.value = pRes.value
        else errors.push(pRes.reason instanceof Error ? pRes.reason.message : String(pRes.reason))

        if (errors.length > 0) {
            pushToast('error', `加载权限数据失败: ${errors[0]}`)
        }

        if (!simUserId.value && users.value.length > 0) simUserId.value = users.value[0].id
        if (!simGroupId.value && groups.value.length > 0) simGroupId.value = groups.value[0].id
        if (simMode.value === 'user' && users.value.length === 0 && groups.value.length > 0) {
            simMode.value = 'group'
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

async function handleUpdateUser(id: number, payload: UpdateUserReq) {
    saving.value = true
    try {
        await iamApi.updateUser(id, payload)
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
    if (!window.confirm(`确定删除用户「${u.display_name} (${u.username})」？`)) return
    try {
        await iamApi.deleteUser(u.id)
        pushToast('info', `已删除用户 ${u.username}`)
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

function openCreateGroup() {
    editingGroup.value = null
    groupModalOpen.value = true
}

function openEditGroup(g: PermissionGroupView) {
    editingGroup.value = g
    groupModalOpen.value = true
}

async function handleCreateGroup(payload: CreateGroupReq) {
    saving.value = true
    try {
        await iamApi.createGroup(payload)
        pushToast('success', `已创建权限组 ${payload.name}`)
        groupModalOpen.value = false
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        saving.value = false
    }
}

async function handleUpdateGroup(id: number, payload: UpdateGroupReq) {
    saving.value = true
    try {
        await iamApi.updateGroup(id, payload)
        pushToast('success', `已更新权限组 ${payload.name}`)
        groupModalOpen.value = false
        if (id === currentUser.value?.group_id) {
            await ensureAuthLoaded(true)
        }
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        saving.value = false
    }
}

async function handleDeleteGroup(g: PermissionGroupView) {
    if (!window.confirm(`确定删除权限组「${g.name} (${g.slug})」？`)) return
    try {
        await iamApi.deleteGroup(g.id)
        pushToast('info', `已删除权限组 ${g.name}`)
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

async function handleCreatePermission(payload: CreatePermissionReq) {
    saving.value = true
    try {
        await iamApi.createPermission(payload)
        pushToast('success', `已注册权限 ${payload.code}`)
        permModalOpen.value = false
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        saving.value = false
    }
}

async function handleDeletePermission(p: PermissionView) {
    if (!window.confirm(`确定删除自定义权限「${p.code}」？`)) return
    try {
        await iamApi.deletePermission(p.id)
        pushToast('info', `已删除权限 ${p.code}`)
        await refreshAll()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

async function runSimulator() {
    const action = simAction.value.trim()
    if (!action) {
        pushToast('warning', '请输入要评估的 Action（如 machines:write）')
        return
    }
    if (simMode.value === 'user' && !simUserId.value) {
        pushToast('warning', '请选择要评估的目标用户')
        return
    }
    if (simMode.value === 'group' && !simGroupId.value) {
        pushToast('warning', '请选择要评估的目标权限组')
        return
    }
    simRunning.value = true
    try {
        simResult.value = await iamApi.evaluatePbac({
            user_id: simMode.value === 'user' ? simUserId.value : undefined,
            group_id: simMode.value === 'group' ? simGroupId.value : undefined,
            action,
            resource: simResource.value.trim() || '*',
            scope: simScope.value.trim() || undefined,
            region: simRegion.value.trim() || undefined,
            resource_id: simResourceId.value.trim() || undefined,
            client_ip: simClientIp.value.trim() || undefined,
        })
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        simRunning.value = false
    }
}

onMounted(() => {
    void refreshAll()
})
</script>

<template>
    <div class="flex min-h-full flex-col">
        <ModuleHeader :title="pageTitle">
            <template #actions>
                <button
                    class="flex h-7 items-center gap-1.5 rounded-md px-2 text-[11px] text-base-content/70 transition-colors hover:bg-base-300/60 hover:text-base-content disabled:opacity-40"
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
                    class="flex-1 rounded-md py-1.5 text-[12px] transition-colors"
                    :class="
                        childId === c.id
                            ? 'bg-base-content/[0.08] text-base-content'
                            : 'text-base-content/60 hover:text-base-content'
                    "
                    @click="router.push(c.path)">
                    {{ c.label }}
                </button>
            </div>
        </div>

        <main class="page-shell flex flex-1 flex-col gap-4 pt-4 pb-5">
            <!-- 1. 用户管理 -->
            <section v-if="childId === 'list'" class="panel rise overflow-hidden">
                <div class="flex flex-wrap items-center gap-2.5 border-b border-base-300/60 px-4 py-3">
                    <input
                        v-model="search"
                        type="text"
                        class="input input-sm w-48 sm:w-60"
                        placeholder="搜索用户名 / 名称 / 邮箱" />
                    <Select v-model="filterGroupId" size="sm" class="w-44" :options="groupFilterOptions" />
                    <button
                        v-if="canWriteUsers"
                        type="button"
                        class="btn btn-primary btn-sm ml-auto h-8 min-h-8 px-3 text-[12px]"
                        @click="openCreateUser">
                        + 新建用户
                    </button>
                </div>

                <div class="overflow-x-auto">
                    <table class="w-full text-[13px]">
                        <thead>
                            <tr class="bg-base-200/60">
                                <th class="th px-4 !text-[11.5px]">用户</th>
                                <th class="th px-4 !text-[11.5px]">所属权限组</th>
                                <th class="th px-4 !text-[11.5px]">状态</th>
                                <th class="th px-4 !text-[11.5px]">最近登录</th>
                                <th class="th px-4 !text-[11.5px]">备注</th>
                                <th class="th w-24 px-4 !text-[11.5px] text-right">操作</th>
                            </tr>
                        </thead>
                        <tbody>
                            <tr
                                v-for="u in filteredUsers"
                                :key="u.id"
                                class="border-b border-base-300/50 transition-colors last:border-0 hover:bg-base-200/40">
                                <td class="td px-4 py-3">
                                    <div class="flex items-center gap-2.5">
                                        <span
                                            class="flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-[12px] font-semibold"
                                            :class="
                                                u.enabled
                                                    ? 'bg-primary/15 text-primary'
                                                    : 'bg-base-200 text-base-content/50'
                                            ">
                                            {{ (u.display_name || u.username).slice(0, 1).toUpperCase() }}
                                        </span>
                                        <div class="min-w-0">
                                            <div class="text-[13.5px] font-medium leading-tight">
                                                {{ u.display_name }}
                                            </div>
                                            <div class="num mt-0.5 truncate text-[12px] text-base-content/50">
                                                {{ u.username }}
                                                <span v-if="u.email">· {{ u.email }}</span>
                                            </div>
                                        </div>
                                    </div>
                                </td>
                                <td class="td px-4 py-3">
                                    <div class="flex items-center gap-1.5">
                                        <span class="text-[13px]">{{ u.group_name }}</span>
                                        <span
                                            class="inline-flex items-center rounded px-1.5 py-0.5 text-[11px] font-medium"
                                            :class="
                                                u.group_is_admin
                                                    ? 'bg-primary/10 text-primary'
                                                    : 'bg-base-200 text-base-content/55'
                                            ">
                                            {{ u.group_is_admin ? '管理员组' : '普通组' }}
                                        </span>
                                    </div>
                                </td>
                                <td class="td px-4 py-3">
                                    <span
                                        class="inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-[12px] font-medium"
                                        :class="u.enabled ? 'bg-success/10 text-success' : 'bg-error/10 text-error'">
                                        <span
                                            class="dot !h-1.5 !w-1.5"
                                            :class="u.enabled ? 'bg-success' : 'bg-error'" />
                                        {{ u.enabled ? '启用' : '禁用' }}
                                    </span>
                                </td>
                                <td class="td px-4 py-3">
                                    <div class="text-[13px]">{{ formatTimeAgo(u.last_login_at) }}</div>
                                    <div v-if="u.last_login_ip" class="num text-[12px] text-base-content/45">
                                        {{ u.last_login_ip }}
                                    </div>
                                </td>
                                <td class="td max-w-[220px] truncate px-4 py-3 text-[12px] text-base-content/60">
                                    {{ u.remark || '—' }}
                                </td>
                                <td class="td px-4 py-3 text-right whitespace-nowrap">
                                    <template v-if="canWriteUsers">
                                        <button
                                            type="button"
                                            class="act px-2 py-1 text-[12px]"
                                            @click="openEditUser(u)">
                                            编辑
                                        </button>
                                        <button
                                            type="button"
                                            class="act px-2 py-1 text-[12px] text-error hover:!bg-error/10 hover:!text-error"
                                            @click="handleDeleteUser(u)">
                                            删除
                                        </button>
                                    </template>
                                    <span v-else class="sub">只读</span>
                                </td>
                            </tr>
                        </tbody>
                    </table>
                </div>
            </section>

            <!-- 2. 权限组管理 -->
            <section v-else-if="childId === 'groups'" class="rise flex flex-col gap-4">
                <div class="flex items-center justify-end gap-2">
                    <button
                        v-if="canWriteGroups"
                        type="button"
                        class="btn btn-primary btn-sm h-8 min-h-8 shrink-0 px-3 text-[12px]"
                        @click="openCreateGroup">
                        + 新建权限组
                    </button>
                </div>

                <div class="grid grid-cols-1 items-stretch gap-4 md:grid-cols-2 xl:grid-cols-3">
                    <div
                        v-for="g in groups"
                        :key="g.id"
                        class="panel flex h-full flex-col transition-shadow hover:shadow-md">
                        <!-- 头部 -->
                        <div class="flex items-start gap-3 px-4 pt-4 pb-3">
                            <span
                                class="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-[13px] font-semibold"
                                :class="g.is_admin ? 'bg-primary/10 text-primary' : 'bg-base-200 text-base-content/60'">
                                {{ g.name.slice(0, 1) }}
                            </span>
                            <div class="min-w-0 flex-1">
                                <div class="flex items-center gap-2">
                                    <h3 class="truncate text-[14.5px] font-semibold leading-tight">{{ g.name }}</h3>
                                    <span class="dot" :class="g.enabled ? 'dot-live' : 'dot-error'" />
                                </div>
                                <div class="mt-1.5 flex flex-wrap items-center gap-1.5">
                                    <code class="num text-[11px] text-base-content/50">{{ g.slug }}</code>
                                    <span
                                        class="rounded px-1.5 py-0.5 text-[10.5px] font-medium"
                                        :class="
                                            g.is_admin
                                                ? 'bg-primary/10 text-primary'
                                                : 'bg-base-200 text-base-content/60'
                                        ">
                                        {{ g.is_admin ? '管理员组' : '前台用户组' }}
                                    </span>
                                    <span
                                        v-if="g.is_system"
                                        class="rounded bg-base-200 px-1.5 py-0.5 text-[10.5px] text-base-content/60">
                                        内置
                                    </span>
                                </div>
                            </div>
                            <span
                                class="shrink-0 rounded-full bg-base-200 px-2 py-0.5 text-[11px] text-base-content/60">
                                {{ g.user_count }} 人
                            </span>
                        </div>

                        <p class="px-4 pb-3 text-[12px] leading-relaxed text-base-content/55">
                            {{ g.description || '暂无说明' }}
                        </p>

                        <!-- 直接授权 -->
                        <div class="mx-4 mb-2.5 rounded-lg bg-base-200/60 px-3 py-2.5">
                            <div class="flex items-center justify-between text-[11px] text-base-content/50">
                                <span>直接授权</span>
                                <span class="num">{{ g.grants.length }}</span>
                            </div>
                            <div v-if="g.grants.length > 0" class="mt-2 flex flex-wrap gap-1.5">
                                <span
                                    v-for="gr in g.grants"
                                    :key="gr.code"
                                    class="rounded-md px-2 py-0.5 font-mono text-[11px] ring-1"
                                    :class="
                                        gr.effect === 'deny'
                                            ? 'bg-error/5 text-error ring-error/25'
                                            : 'bg-base-100 text-base-content/80 ring-base-300'
                                    ">
                                    {{ gr.effect === 'deny' ? 'DENY ' : '' }}{{ gr.code }}
                                </span>
                            </div>
                            <div v-else class="mt-1.5 text-[11.5px] text-base-content/40">未授予任何权限</div>
                        </div>

                        <!-- PBAC 条件策略 -->
                        <div class="mx-4 mb-3 rounded-lg bg-base-200/60 px-3 py-2.5">
                            <div class="flex items-center justify-between text-[11px] text-base-content/50">
                                <span>条件策略</span>
                                <span class="num">{{ g.policies.length }}</span>
                            </div>
                            <div v-if="g.policies.length > 0" class="mt-2 flex flex-col gap-2">
                                <div
                                    v-for="(st, i) in g.policies"
                                    :key="i"
                                    class="flex flex-wrap items-center gap-1.5 text-[11.5px] leading-relaxed">
                                    <span
                                        class="rounded px-1.5 py-0.5 font-mono text-[10.5px] font-semibold uppercase"
                                        :class="
                                            st.effect === 'deny'
                                                ? 'bg-error/10 text-error'
                                                : 'bg-primary/10 text-primary'
                                        ">
                                        {{ st.effect }}
                                    </span>
                                    <code class="num text-base-content/85">{{ st.actions.join(', ') }}</code>
                                    <span class="text-base-content/40">on</span>
                                    <code class="num text-base-content/60">{{ st.resources.join(', ') }}</code>
                                    <span
                                        v-if="st.conditions?.regions?.length"
                                        class="rounded bg-base-100 px-1.5 py-0.5 font-mono text-[10.5px] text-base-content/60 ring-1 ring-base-300">
                                        region={{ st.conditions.regions.join('|') }}
                                    </span>
                                    <span
                                        v-if="st.conditions?.scopes?.length"
                                        class="rounded bg-base-100 px-1.5 py-0.5 font-mono text-[10.5px] text-base-content/60 ring-1 ring-base-300">
                                        scope={{ st.conditions.scopes.join('|') }}
                                    </span>
                                </div>
                            </div>
                            <div v-else class="mt-1.5 text-[11.5px] text-base-content/40">无附加条件策略</div>
                        </div>

                        <!-- 操作栏 -->
                        <div
                            class="mt-auto flex items-center justify-end gap-1 border-t border-base-300/60 px-4 py-2.5">
                            <button
                                v-if="canWriteGroups"
                                type="button"
                                class="act px-2 py-1 text-[12px]"
                                @click="openEditGroup(g)">
                                编辑策略与权限
                            </button>
                            <button
                                v-if="canWriteGroups && !g.is_system"
                                type="button"
                                class="act px-2 py-1 text-[12px] text-error hover:!bg-error/10 hover:!text-error disabled:pointer-events-none disabled:opacity-40"
                                :disabled="g.user_count > 0"
                                :title="g.user_count > 0 ? '请先转移组内成员' : '删除权限组'"
                                @click="handleDeleteGroup(g)">
                                删除
                            </button>
                        </div>
                    </div>
                </div>
            </section>

            <!-- 3. 原子权限与 PBAC 策略模拟器 -->
            <div v-else class="rise flex flex-col gap-4">
                <!-- PBAC 模拟器 -->
                <section class="panel px-5 pt-4 pb-5">
                    <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
                        <div>
                            <h2 class="text-[14px] font-semibold">PBAC 实时策略评估器</h2>
                        </div>
                        <div class="glass-soft flex gap-1 rounded-md p-0.5 text-[11px]">
                            <button
                                type="button"
                                class="rounded px-2 py-0.5"
                                :class="
                                    simMode === 'user' ? 'bg-base-content/10 text-base-content' : 'text-base-content/60'
                                "
                                @click="simMode = 'user'">
                                按用户评估
                            </button>
                            <button
                                type="button"
                                class="rounded px-2 py-0.5"
                                :class="
                                    simMode === 'group'
                                        ? 'bg-base-content/10 text-base-content'
                                        : 'text-base-content/60'
                                "
                                @click="simMode = 'group'">
                                按权限组评估
                            </button>
                        </div>
                    </div>

                    <form class="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4" @submit.prevent="runSimulator">
                        <div v-if="simMode === 'user'">
                            <label class="field-label">目标用户</label>
                            <select v-model.number="simUserId" class="select select-sm w-full">
                                <option v-for="u in users" :key="u.id" :value="u.id">
                                    {{ u.username }} ({{ u.group_name }})
                                </option>
                            </select>
                        </div>
                        <div v-else>
                            <label class="field-label">目标权限组</label>
                            <select v-model.number="simGroupId" class="select select-sm w-full">
                                <option v-for="g in groups" :key="g.id" :value="g.id">{{ g.name }}</option>
                            </select>
                        </div>

                        <div>
                            <label class="field-label">Action</label>
                            <input
                                v-model="simAction"
                                list="pbac-action-list"
                                type="text"
                                class="input input-sm num w-full"
                                placeholder="machines:write" />
                            <datalist id="pbac-action-list">
                                <option v-for="p in permissions" :key="p.code" :value="p.code" />
                            </datalist>
                        </div>

                        <div>
                            <label class="field-label">Resource</label>
                            <input
                                v-model="simResource"
                                type="text"
                                class="input input-sm num w-full"
                                placeholder="machines" />
                        </div>

                        <div>
                            <label class="field-label">Scope</label>
                            <select v-model="simScope" class="select select-sm w-full">
                                <option value="admin">admin</option>
                                <option value="portal">portal</option>
                                <option value="">不限</option>
                            </select>
                        </div>

                        <div>
                            <label class="field-label">Region（可选）</label>
                            <input
                                v-model="simRegion"
                                type="text"
                                class="input input-sm num w-full uppercase"
                                placeholder="HK" />
                        </div>

                        <div>
                            <label class="field-label">Resource ID（可选）</label>
                            <input
                                v-model="simResourceId"
                                type="text"
                                class="input input-sm num w-full"
                                placeholder="hk-01" />
                        </div>

                        <div>
                            <label class="field-label">Client IP（可选）</label>
                            <input
                                v-model="simClientIp"
                                type="text"
                                class="input input-sm num w-full"
                                placeholder="10.0.0.1" />
                        </div>

                        <div class="flex items-end">
                            <button
                                type="submit"
                                class="btn btn-primary btn-sm h-8 min-h-8 w-full text-[12px]"
                                :disabled="simRunning">
                                <span v-if="simRunning" class="loading loading-spinner loading-xs" />
                                执行评估
                            </button>
                        </div>
                    </form>

                    <div
                        v-if="simResult"
                        class="mt-3 flex flex-wrap items-center gap-2.5 rounded-lg px-3.5 py-2.5 text-[12px]"
                        :class="simResult.allowed ? 'bg-success/10 text-success' : 'bg-error/10 text-error'">
                        <span class="dot" :class="simResult.allowed ? 'dot-live' : 'dot-error'" />
                        <span class="font-semibold">{{ simResult.allowed ? 'ALLOW（允许）' : 'DENY（拒绝）' }}</span>
                        <span class="text-base-content/75">· {{ simResult.reason }}</span>
                    </div>
                </section>

                <!-- 原子权限目录 -->
                <section class="panel overflow-hidden">
                    <div class="flex items-center justify-between border-b border-base-300/60 px-4 py-3">
                        <div>
                            <h2 class="text-[14px] font-semibold">原子权限目录</h2>
                        </div>
                        <button
                            v-if="canWriteGroups"
                            type="button"
                            class="btn btn-primary btn-sm h-8 min-h-8 px-3 text-[12px]"
                            @click="permModalOpen = true">
                            + 新增权限
                        </button>
                    </div>

                    <div class="overflow-x-auto">
                        <table class="w-full text-[13px]">
                            <thead>
                                <tr>
                                    <th class="th">
                                        <button
                                            type="button"
                                            class="flex items-center gap-1 transition-colors hover:text-base-content"
                                            @click="permToggleSort('code')">
                                            标识
                                            <span
                                                class="text-[9px]"
                                                :class="permSortDir('code') ? 'text-primary' : 'text-base-content/30'">
                                                {{ permSortDir('code') === 'desc' ? '▼' : '▲' }}
                                            </span>
                                        </button>
                                    </th>
                                    <th class="th">
                                        <button
                                            type="button"
                                            class="flex items-center gap-1 transition-colors hover:text-base-content"
                                            @click="permToggleSort('name')">
                                            名称
                                            <span
                                                class="text-[9px]"
                                                :class="permSortDir('name') ? 'text-primary' : 'text-base-content/30'">
                                                {{ permSortDir('name') === 'desc' ? '▼' : '▲' }}
                                            </span>
                                        </button>
                                    </th>
                                    <th class="th">
                                        <button
                                            type="button"
                                            class="flex items-center gap-1 transition-colors hover:text-base-content"
                                            @click="permToggleSort('resource')">
                                            资源 / 操作
                                            <span
                                                class="text-[9px]"
                                                :class="
                                                    permSortDir('resource') ? 'text-primary' : 'text-base-content/30'
                                                ">
                                                {{ permSortDir('resource') === 'desc' ? '▼' : '▲' }}
                                            </span>
                                        </button>
                                    </th>
                                    <th class="th">
                                        <button
                                            type="button"
                                            class="flex items-center gap-1 transition-colors hover:text-base-content"
                                            @click="permToggleSort('category')">
                                            分类
                                            <span
                                                class="text-[9px]"
                                                :class="
                                                    permSortDir('category') ? 'text-primary' : 'text-base-content/30'
                                                ">
                                                {{ permSortDir('category') === 'desc' ? '▼' : '▲' }}
                                            </span>
                                        </button>
                                    </th>
                                    <th class="th">说明</th>
                                    <th class="th text-right">操作</th>
                                </tr>
                            </thead>
                            <tbody>
                                <tr
                                    v-for="p in permRows"
                                    :key="p.id"
                                    class="border-b border-base-300/40 last:border-0 hover:bg-base-content/[0.03]">
                                    <td class="td">
                                        <code class="chip">{{ p.code }}</code>
                                    </td>
                                    <td class="td font-medium">{{ p.name }}</td>
                                    <td class="td num text-base-content/70">{{ p.resource }} / {{ p.action }}</td>
                                    <td class="td">
                                        <span class="num text-[12px] text-base-content/65">{{ p.category }}</span>
                                    </td>
                                    <td class="td text-base-content/65">{{ p.description || '-' }}</td>
                                    <td class="td text-right">
                                        <span v-if="p.is_system" class="sub">内置</span>
                                        <button
                                            v-else-if="canWriteGroups"
                                            type="button"
                                            class="act text-error hover:bg-error/10 hover:text-error"
                                            @click="handleDeletePermission(p)">
                                            删除
                                        </button>
                                    </td>
                                </tr>
                            </tbody>
                        </table>
                    </div>

                    <TablePagination
                        :total="permTotal"
                        :page-index="permPageIndex"
                        :page-count="permPageCount"
                        :page-size="permPageSize"
                        :can-prev="permTable.getCanPreviousPage()"
                        :can-next="permTable.getCanNextPage()"
                        :page-sizes="[10, 20, 50]"
                        @update:page-size="permPageSize = $event"
                        @prev="permTable.previousPage()"
                        @next="permTable.nextPage()" />
                </section>
            </div>
        </main>

        <UserEditorModal
            :open="userModalOpen"
            :editing="editingUser"
            :groups="groups"
            :saving="saving"
            @close="userModalOpen = false"
            @create="handleCreateUser"
            @update="handleUpdateUser" />

        <GroupEditorModal
            :open="groupModalOpen"
            :editing="editingGroup"
            :permissions="permissions"
            :saving="saving"
            @close="groupModalOpen = false"
            @create="handleCreateGroup"
            @update="handleUpdateGroup" />

        <PermissionCreateModal
            :open="permModalOpen"
            :saving="saving"
            @close="permModalOpen = false"
            @create="handleCreatePermission" />
    </div>
</template>
