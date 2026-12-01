<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import ModuleHeader from '../../components/layout/ModuleHeader.vue'
import GroupEditorModal from '../../components/users/GroupEditorModal.vue'
import PermissionCreateModal from '../../components/users/PermissionCreateModal.vue'
import UserEditorModal from '../../components/users/UserEditorModal.vue'
import { useAuth } from '../../composables/useAuth'
import { useToast } from '../../composables/useToast'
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
const { pushToast } = useToast()

const children = computed(() =>
    (findModule('users')?.children ?? []).filter((c) => !c.permission || hasPermission(c.permission)),
)
const childId = computed(() => route.meta.child || 'list')

const users = ref<UserView[]>([])
const groups = ref<PermissionGroupView[]>([])
const permissions = ref<PermissionView[]>([])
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
        <ModuleHeader title="用户权限">
            <template #badge>
                <span class="num text-[11px] text-base-content/70">
                    {{ users.length }} 用户 · {{ groups.length }} 权限组 · {{ permissions.length }} 权限 (PBAC)
                </span>
            </template>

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
        <div class="mx-auto w-full max-w-[1560px] px-4 pt-3 md:hidden">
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

        <main class="mx-auto flex w-full max-w-[1560px] flex-1 flex-col gap-4 px-4 py-4 sm:px-6">
            <!-- 1. 用户管理 -->
            <section v-if="childId === 'list'" class="panel rise overflow-hidden">
                <div class="flex flex-wrap items-center gap-2.5 border-b border-base-300/60 px-4 py-3">
                    <input
                        v-model="search"
                        type="text"
                        class="input input-sm w-48 sm:w-60"
                        placeholder="搜索用户名 / 名称 / 邮箱" />
                    <select v-model="filterGroupId" class="select select-sm w-44">
                        <option value="all">全部权限组</option>
                        <option v-for="g in groups" :key="g.id" :value="g.id">{{ g.name }}</option>
                    </select>
                    <button
                        v-if="canWriteUsers"
                        type="button"
                        class="btn btn-primary btn-sm ml-auto h-8 min-h-8 px-3 text-[12px]"
                        @click="openCreateUser">
                        + 新建用户
                    </button>
                </div>

                <div class="overflow-x-auto">
                    <table class="w-full text-[12.5px]">
                        <thead>
                            <tr>
                                <th class="th">用户</th>
                                <th class="th">所属权限组</th>
                                <th class="th">状态</th>
                                <th class="th">最近登录</th>
                                <th class="th">备注</th>
                                <th class="th text-right">操作</th>
                            </tr>
                        </thead>
                        <tbody>
                            <tr
                                v-for="u in filteredUsers"
                                :key="u.id"
                                class="border-b border-base-300/40 last:border-0 hover:bg-base-content/[0.03]">
                                <td class="td">
                                    <div class="font-medium">{{ u.display_name }}</div>
                                    <div class="num text-[11px] text-base-content/55">
                                        {{ u.username }}
                                        <span v-if="u.email">· {{ u.email }}</span>
                                    </div>
                                </td>
                                <td class="td">
                                    <div class="flex items-center gap-1.5">
                                        <span class="font-medium">{{ u.group_name }}</span>
                                        <span
                                            class="chip text-[9.5px]"
                                            :class="u.group_is_admin ? 'text-primary' : 'text-base-content/60'">
                                            {{ u.group_is_admin ? '管理员组' : '普通组' }}
                                        </span>
                                    </div>
                                </td>
                                <td class="td">
                                    <span class="inline-flex items-center gap-1.5 text-[11.5px]">
                                        <span class="dot" :class="u.enabled ? 'dot-live' : 'dot-error'" />
                                        {{ u.enabled ? '启用' : '禁用' }}
                                    </span>
                                </td>
                                <td class="td">
                                    <div class="text-[12px]">{{ formatTimeAgo(u.last_login_at) }}</div>
                                    <div v-if="u.last_login_ip" class="num text-[10.5px] text-base-content/50">
                                        {{ u.last_login_ip }}
                                    </div>
                                </td>
                                <td class="td max-w-[200px] truncate text-base-content/65">
                                    {{ u.remark || '-' }}
                                </td>
                                <td class="td text-right whitespace-nowrap">
                                    <template v-if="canWriteUsers">
                                        <button type="button" class="act" @click="openEditUser(u)">编辑</button>
                                        <button
                                            type="button"
                                            class="act ml-1 text-error hover:bg-error/10 hover:text-error"
                                            :disabled="currentUser?.id === u.id"
                                            @click="handleDeleteUser(u)">
                                            删除
                                        </button>
                                    </template>
                                    <span v-else class="sub">只读</span>
                                </td>
                            </tr>
                            <tr v-if="filteredUsers.length === 0">
                                <td colspan="6" class="td py-8 text-center text-base-content/55">暂无匹配用户</td>
                            </tr>
                        </tbody>
                    </table>
                </div>
            </section>

            <!-- 2. 权限组管理 -->
            <section v-else-if="childId === 'groups'" class="rise flex flex-col gap-4">
                <div class="flex items-center justify-between gap-2">
                    <div>
                        <h2 class="text-[14px] font-semibold">PBAC 权限组</h2>
                        <p class="sub">
                            权限组组合了原子权限（Allow / Deny）与条件策略规则；仅标记为「管理员组」且允许
                            `admin:access` 的组可登录后台。
                        </p>
                    </div>
                    <button
                        v-if="canWriteGroups"
                        type="button"
                        class="btn btn-primary btn-sm h-8 min-h-8 shrink-0 px-3 text-[12px]"
                        @click="openCreateGroup">
                        + 新建权限组
                    </button>
                </div>

                <div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
                    <div v-for="g in groups" :key="g.id" class="glass-card flex flex-col gap-3 p-5">
                        <div class="flex items-start justify-between gap-2">
                            <div class="min-w-0">
                                <div class="flex flex-wrap items-center gap-2">
                                    <span class="dot" :class="g.enabled ? 'dot-live' : 'dot-error'" />
                                    <h3 class="text-[14px] font-semibold text-[color:var(--card-fg)]">{{ g.name }}</h3>
                                    <code class="num text-[11px] text-[color:var(--card-fg-soft)]">{{ g.slug }}</code>
                                    <span
                                        class="chip text-[9.5px]"
                                        :class="g.is_admin ? 'text-primary' : 'text-secondary'">
                                        {{ g.is_admin ? '管理员组' : '前台用户组' }}
                                    </span>
                                    <span v-if="g.is_system" class="chip text-[9.5px]">内置</span>
                                </div>
                                <p class="sub mt-1">{{ g.description || '无说明' }}</p>
                            </div>
                            <span class="num shrink-0 text-[11.5px] text-[color:var(--card-fg-soft)]">
                                {{ g.user_count }} 人
                            </span>
                        </div>

                        <!-- 权限授予摘要 -->
                        <div class="tile p-3">
                            <div class="micro mb-1.5">直接权限授予 ({{ g.grants.length }})</div>
                            <div class="flex flex-wrap gap-1">
                                <span
                                    v-for="gr in g.grants"
                                    :key="gr.code"
                                    class="rounded px-1.5 py-0.5 font-mono text-[10px]"
                                    :class="
                                        gr.effect === 'deny' ? 'bg-error/15 text-error' : 'bg-success/15 text-success'
                                    ">
                                    {{ gr.effect === 'deny' ? 'DENY ' : '' }}{{ gr.code }}
                                </span>
                                <span v-if="g.grants.length === 0" class="sub">无直接授权</span>
                            </div>
                        </div>

                        <!-- PBAC 策略摘要 -->
                        <div class="tile p-3">
                            <div class="micro mb-1.5">PBAC 条件策略 ({{ g.policies.length }})</div>
                            <div v-if="g.policies.length === 0" class="sub">无附加条件策略</div>
                            <div v-else class="flex flex-col gap-1.5">
                                <div
                                    v-for="(st, i) in g.policies"
                                    :key="i"
                                    class="flex flex-wrap items-center gap-1.5 text-[11px]">
                                    <span
                                        class="rounded px-1.5 py-0.5 font-mono text-[10px] font-semibold uppercase"
                                        :class="
                                            st.effect === 'deny'
                                                ? 'bg-error/15 text-error'
                                                : 'bg-primary/15 text-primary'
                                        ">
                                        {{ st.effect }}
                                    </span>
                                    <code class="num text-[color:var(--card-fg)]">{{ st.actions.join(', ') }}</code>
                                    <span class="text-[color:var(--card-fg-soft)]">on</span>
                                    <code class="num text-[color:var(--card-fg-soft)]">
                                        {{ st.resources.join(', ') }}
                                    </code>
                                    <span v-if="st.conditions?.regions?.length" class="chip text-[9.5px]">
                                        region={{ st.conditions.regions.join('|') }}
                                    </span>
                                    <span v-if="st.conditions?.scopes?.length" class="chip text-[9.5px]">
                                        scope={{ st.conditions.scopes.join('|') }}
                                    </span>
                                </div>
                            </div>
                        </div>

                        <div v-if="canWriteGroups" class="mt-auto flex items-center justify-end gap-2 pt-1">
                            <button
                                type="button"
                                class="btn btn-ghost btn-xs h-7 min-h-7 px-2.5 text-[11.5px] font-normal"
                                @click="openEditGroup(g)">
                                编辑策略与权限
                            </button>
                            <button
                                v-if="!g.is_system"
                                type="button"
                                class="btn btn-ghost btn-xs h-7 min-h-7 px-2.5 text-[11.5px] font-normal text-error hover:bg-error/10"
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
                <section class="panel px-5 py-4">
                    <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
                        <div>
                            <h2 class="text-[14px] font-semibold">PBAC 实时策略评估器</h2>
                            <p class="sub">输入主体与上下文参数，验证显式拒绝、管理员组门禁与条件策略的真实判定结果</p>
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
                            <p class="sub">所有内置与自定义 PBAC 权限标识（resource:action）</p>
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
                        <table class="w-full text-[12.5px]">
                            <thead>
                                <tr>
                                    <th class="th">标识</th>
                                    <th class="th">名称</th>
                                    <th class="th">资源 / 操作</th>
                                    <th class="th">分类</th>
                                    <th class="th">说明</th>
                                    <th class="th text-right">操作</th>
                                </tr>
                            </thead>
                            <tbody>
                                <tr
                                    v-for="p in permissions"
                                    :key="p.id"
                                    class="border-b border-base-300/40 last:border-0 hover:bg-base-content/[0.03]">
                                    <td class="td">
                                        <code class="chip text-[10.5px]">{{ p.code }}</code>
                                    </td>
                                    <td class="td font-medium">{{ p.name }}</td>
                                    <td class="td num text-base-content/70">{{ p.resource }} / {{ p.action }}</td>
                                    <td class="td">
                                        <span class="num text-[11px] text-base-content/65">{{ p.category }}</span>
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
