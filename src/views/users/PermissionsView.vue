<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import ModuleHeader from '../../components/layout/ModuleHeader.vue'
import GroupEditorModal from '../../components/users/GroupEditorModal.vue'
import PermissionCreateModal from '../../components/users/PermissionCreateModal.vue'
import Select from '../../components/ui/Select.vue'
import { useAuth } from '../../composables/useAuth'
import { useToast } from '../../composables/useToast'
import { useI18n } from '../../i18n'
import type {
    CreateGroupReq,
    CreatePermissionReq,
    EvalDecisionView,
    PermissionGroupView,
    PermissionView,
    PolicyEffect,
    PolicyStatement,
    UpdateGroupReq,
    UserView,
} from '../../shared/api/models'
import { iamApi } from '../../shared/api/modules/iam'
import { findModule } from '../../shared/constants/modules'
import { groupByCategory, permissionCategoryLabel } from '../../shared/constants/permissions'

type Pane = 'group' | 'catalog' | 'simulate'

const route = useRoute()
const router = useRouter()
const { user: currentUser, hasPermission, ensureAuthLoaded } = useAuth()
const { t } = useI18n()
const { pushToast } = useToast()

const subPages = computed(() =>
    (findModule('users')?.children ?? []).filter((c) => !c.permission || hasPermission(c.permission)),
)

const users = ref<UserView[]>([])
const groups = ref<PermissionGroupView[]>([])
const permissions = ref<PermissionView[]>([])
const loading = ref(false)
const saving = ref(false)

const canWrite = computed(() => hasPermission('groups:write'))
const canReadUsers = computed(() => hasPermission('users:read'))

// ---- 当前视图：某个权限组 / 权限目录 / 策略评估，记在地址栏里刷新不丢 ----
const pane = ref<Pane>('group')
const selectedGroupId = ref(0)

const selectedGroup = computed(
    () => groups.value.find((g) => g.id === selectedGroupId.value) ?? groups.value[0] ?? null,
)

function syncQuery() {
    const query: Record<string, string> =
        pane.value === 'group' ? (selectedGroup.value ? { group: selectedGroup.value.slug } : {}) : { view: pane.value }
    void router.replace({ query })
}

function selectGroup(g: PermissionGroupView) {
    pane.value = 'group'
    selectedGroupId.value = g.id
    syncQuery()
}

function openPane(p: Exclude<Pane, 'group'>) {
    pane.value = p
    syncQuery()
}

function applyQuery() {
    const view = route.query.view
    if (view === 'catalog' || view === 'simulate') {
        pane.value = view
        return
    }
    pane.value = 'group'
    const slug = route.query.group
    const g = groups.value.find((x) => x.slug === slug)
    if (g) selectedGroupId.value = g.id
}

async function refreshAll() {
    loading.value = true
    try {
        const [uRes, gRes, pRes] = await Promise.allSettled([
            canReadUsers.value ? iamApi.listUsers() : Promise.resolve([] as UserView[]),
            iamApi.listGroups(),
            iamApi.listPermissions(),
        ])
        const errors: string[] = []
        if (uRes.status === 'fulfilled') users.value = uRes.value
        else errors.push(String(uRes.reason instanceof Error ? uRes.reason.message : uRes.reason))
        if (gRes.status === 'fulfilled') groups.value = gRes.value
        else errors.push(String(gRes.reason instanceof Error ? gRes.reason.message : gRes.reason))
        if (pRes.status === 'fulfilled') permissions.value = pRes.value
        else errors.push(String(pRes.reason instanceof Error ? pRes.reason.message : pRes.reason))
        if (errors.length > 0) pushToast('error', `加载权限数据失败: ${errors[0]}`)

        if (!simUserId.value && users.value.length > 0) simUserId.value = users.value[0].id
        if (!simGroupId.value && groups.value.length > 0) simGroupId.value = groups.value[0].id
        if (users.value.length === 0) simMode.value = 'group'
    } finally {
        loading.value = false
    }
}

// ---- 权限组详情 ----
const ORPHAN = '__orphan'

function grantsOf(g: PermissionGroupView | null) {
    const map = new Map<string, PolicyEffect>()
    for (const gr of g?.grants ?? []) map.set(gr.code, gr.effect)
    return map
}

const selectedGrants = computed(() => grantsOf(selectedGroup.value))

/** 权限目录按分类展开，并附上组里授予了但目录里已经没有的权限 */
const selectedCategories = computed(() => {
    const known = new Set(permissions.value.map((p) => p.code))
    const orphans: PermissionView[] = (selectedGroup.value?.grants ?? [])
        .filter((gr) => !known.has(gr.code))
        .map((gr) => ({
            id: -1,
            code: gr.code,
            name: gr.code,
            resource: '',
            action: '',
            category: ORPHAN,
            description: '',
            is_system: false,
            created_at: 0,
        }))
    return groupByCategory([...permissions.value, ...orphans])
})

function categoryLabel(c: string) {
    return c === ORPHAN ? '目录中不存在的权限' : permissionCategoryLabel(c)
}

function countEffect(g: PermissionGroupView | null, effect: PolicyEffect) {
    return (g?.grants ?? []).filter((gr) => gr.effect === effect).length
}

function grantedIn(list: PermissionView[]) {
    return list.filter((p) => selectedGrants.value.has(p.code)).length
}

const members = computed(() => users.value.filter((u) => u.group_id === selectedGroup.value?.id))

function initial(name: string) {
    return (name || '?').slice(0, 1).toUpperCase()
}

function groupTone(g: PermissionGroupView) {
    if (!g.enabled) return 'bg-error/10 text-error'
    return g.is_admin ? 'bg-primary/12 text-primary' : 'bg-base-content/[0.07] text-base-content/70'
}

function wildcard(values: string[], all: string) {
    return values.length === 0 || values.includes('*') ? [all] : values
}

function conditionChips(st: PolicyStatement) {
    const c = st.conditions ?? {}
    const chips: { label: string; value: string }[] = []
    if (c.scopes?.length) chips.push({ label: '范围', value: c.scopes.join(' / ') })
    if (c.regions?.length) chips.push({ label: '地区', value: c.regions.join(' / ') })
    if (c.resource_ids?.length) chips.push({ label: '资源 ID', value: c.resource_ids.join(' / ') })
    if (c.ip_prefixes?.length) chips.push({ label: 'IP', value: c.ip_prefixes.join(' / ') })
    return chips
}

// ---- 权限目录 ----
const catalogQuery = ref('')

const catalogCategories = computed(() => {
    const q = catalogQuery.value.trim().toLowerCase()
    const list = q
        ? permissions.value.filter((p) =>
              [p.code, p.name, p.description, permissionCategoryLabel(p.category)].some((s) =>
                  s.toLowerCase().includes(q),
              ),
          )
        : permissions.value
    return groupByCategory(list)
})

function holdersOf(code: string) {
    const out: { group: PermissionGroupView; effect: PolicyEffect }[] = []
    for (const g of groups.value) {
        const effect = g.grants.find((gr) => gr.code === code)?.effect
        if (effect) out.push({ group: g, effect })
    }
    return out
}

// ---- 策略评估 ----
interface SimRecord {
    id: number
    target: string
    action: string
    resource: string
    extras: string[]
    result: EvalDecisionView
    at: Date
}

const simMode = ref<'user' | 'group'>('user')
const simUserId = ref(0)
const simGroupId = ref(0)
const simAction = ref('admin:access')
const simResource = ref('admin')
const simScope = ref<string>('admin')
const simRegion = ref('')
const simResourceId = ref('')
const simClientIp = ref('')
const simRunning = ref(false)
const simHistory = ref<SimRecord[]>([])
let simSeq = 0

const simUserOptions = computed(() =>
    users.value.map((u) => ({ value: u.id, label: `${u.display_name || u.username} · ${u.group_name}` })),
)
const simGroupOptions = computed(() => groups.value.map((g) => ({ value: g.id, label: g.name })))
const scopeOptions = [
    { value: 'admin', label: 'admin（后台）' },
    { value: 'portal', label: 'portal（前台）' },
    { value: 'any', label: '不限' },
]
const simLatest = computed(() => simHistory.value[0] ?? null)

// 选中目录里的权限时，资源跟着换成它对应的资源
watch(simAction, (code) => {
    const p = permissions.value.find((x) => x.code === code.trim())
    if (p?.resource) simResource.value = p.resource
})

function testGroup(g: PermissionGroupView) {
    simMode.value = 'group'
    simGroupId.value = g.id
    openPane('simulate')
}

async function runSimulator() {
    const action = simAction.value.trim()
    if (!action) {
        pushToast('warning', '请输入要评估的操作（如 machines:write）')
        return
    }
    const target =
        simMode.value === 'user'
            ? users.value.find((u) => u.id === simUserId.value)
            : groups.value.find((g) => g.id === simGroupId.value)
    if (!target) {
        pushToast('warning', simMode.value === 'user' ? '请选择要评估的用户' : '请选择要评估的权限组')
        return
    }
    const resource = simResource.value.trim() || '*'
    const extras = [
        simScope.value !== 'any' && `scope=${simScope.value}`,
        simRegion.value.trim() && `region=${simRegion.value.trim().toUpperCase()}`,
        simResourceId.value.trim() && `id=${simResourceId.value.trim()}`,
        simClientIp.value.trim() && `ip=${simClientIp.value.trim()}`,
    ].filter(Boolean) as string[]
    simRunning.value = true
    try {
        const result = await iamApi.evaluatePbac({
            user_id: simMode.value === 'user' ? simUserId.value : undefined,
            group_id: simMode.value === 'group' ? simGroupId.value : undefined,
            action,
            resource,
            scope: simScope.value === 'any' ? undefined : simScope.value,
            region: simRegion.value.trim() || undefined,
            resource_id: simResourceId.value.trim() || undefined,
            client_ip: simClientIp.value.trim() || undefined,
        })
        const name = 'username' in target ? target.display_name || target.username : target.name
        simHistory.value = [
            { id: ++simSeq, target: name, action, resource, extras, result, at: new Date() },
            ...simHistory.value,
        ].slice(0, 8)
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        simRunning.value = false
    }
}

function clock(d: Date) {
    return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' })
}

// ---- 弹窗与写操作 ----
const groupModalOpen = ref(false)
const editingGroup = ref<PermissionGroupView | null>(null)
const permModalOpen = ref(false)

function openCreateGroup() {
    editingGroup.value = null
    groupModalOpen.value = true
}

function openEditGroup(g: PermissionGroupView) {
    editingGroup.value = g
    groupModalOpen.value = true
}

async function withSaving(fn: () => Promise<void>) {
    saving.value = true
    try {
        await fn()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        saving.value = false
    }
}

function handleCreateGroup(payload: CreateGroupReq) {
    void withSaving(async () => {
        await iamApi.createGroup(payload)
        pushToast('success', `已创建权限组 ${payload.name}`)
        groupModalOpen.value = false
        await refreshAll()
        const g = groups.value.find((x) => x.slug === payload.slug)
        if (g) selectGroup(g)
    })
}

function handleUpdateGroup(id: number, payload: UpdateGroupReq) {
    void withSaving(async () => {
        await iamApi.updateGroup(id, payload)
        pushToast('success', `已更新权限组 ${payload.name}`)
        groupModalOpen.value = false
        if (id === currentUser.value?.group_id) await ensureAuthLoaded(true)
        await refreshAll()
    })
}

async function handleDeleteGroup(g: PermissionGroupView) {
    if (!window.confirm(`确定删除权限组「${g.name} (${g.slug})」？`)) return
    try {
        await iamApi.deleteGroup(g.id)
        pushToast('info', `已删除权限组 ${g.name}`)
        await refreshAll()
        if (groups.value[0]) selectGroup(groups.value[0])
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

function handleCreatePermission(payload: CreatePermissionReq) {
    void withSaving(async () => {
        await iamApi.createPermission(payload)
        pushToast('success', `已注册权限 ${payload.code}`)
        permModalOpen.value = false
        await refreshAll()
    })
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

onMounted(async () => {
    await refreshAll()
    applyQuery()
})
</script>

<template>
    <div class="flex min-h-full flex-col">
        <ModuleHeader :title="t('nav.permissions')">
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
                    v-for="c in subPages"
                    :key="c.id"
                    type="button"
                    class="flex-1 rounded-md py-1.5 text-[13px] transition-colors"
                    :class="
                        c.id === 'permissions'
                            ? 'bg-base-content/[0.08] text-base-content'
                            : 'text-base-content/60 hover:text-base-content'
                    "
                    @click="router.push(c.path)">
                    {{ t(c.label) }}
                </button>
            </div>
        </div>

        <main class="page-shell grid flex-1 grid-cols-1 items-start gap-4 pt-4 pb-5 lg:grid-cols-[272px_minmax(0,1fr)]">
            <!-- 左侧：权限组与工具 -->
            <aside class="panel rise overflow-hidden lg:sticky lg:top-4">
                <div class="flex items-center justify-between px-4 pt-3.5 pb-1.5">
                    <span class="micro">权限组 · {{ groups.length }}</span>
                    <button
                        v-if="canWrite"
                        type="button"
                        class="act inline-flex items-center gap-1 !text-[12.5px] !text-primary hover:!bg-primary/10"
                        @click="openCreateGroup">
                        <svg
                            viewBox="0 0 24 24"
                            class="h-3.5 w-3.5"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="2"
                            stroke-linecap="round"
                            aria-hidden="true">
                            <path d="M12 5v14M5 12h14" />
                        </svg>
                        新建
                    </button>
                </div>
                <nav class="flex flex-col gap-0.5 px-2 pb-2 max-lg:max-h-80 max-lg:overflow-y-auto">
                    <button
                        v-for="g in groups"
                        :key="g.id"
                        type="button"
                        class="relative flex w-full items-center gap-3 rounded-lg px-2.5 py-2 text-left transition-colors"
                        :class="
                            pane === 'group' && selectedGroup?.id === g.id
                                ? 'bg-primary/[0.08]'
                                : 'hover:bg-base-content/[0.04]'
                        "
                        @click="selectGroup(g)">
                        <span
                            class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-[13px] font-semibold"
                            :class="groupTone(g)">
                            {{ initial(g.name) }}
                        </span>
                        <span class="min-w-0 flex-1">
                            <span class="flex items-center gap-1.5">
                                <span
                                    class="truncate text-[14px] font-medium"
                                    :class="pane === 'group' && selectedGroup?.id === g.id ? 'text-primary' : ''">
                                    {{ g.name }}
                                </span>
                                <span v-if="!g.enabled" class="dot dot-error" title="已停用" />
                            </span>
                            <span class="mt-0.5 block truncate text-[12px] text-base-content/50">
                                {{ g.is_admin ? '管理员' : '前台用户' }} · {{ g.user_count }} 人
                            </span>
                        </span>
                        <span class="num shrink-0 text-[12px] text-base-content/40" title="已授予的权限">
                            {{ countEffect(g, 'allow') }}
                        </span>
                    </button>
                    <p v-if="!loading && groups.length === 0" class="px-2.5 py-3 text-[13px] text-base-content/45">
                        还没有权限组
                    </p>
                </nav>

                <div class="flex flex-col gap-0.5 border-t border-base-300/70 p-2">
                    <button
                        type="button"
                        class="flex w-full items-center gap-3 rounded-lg px-2.5 py-2 text-left text-[14px] transition-colors"
                        :class="pane === 'catalog' ? 'bg-primary/[0.08] text-primary' : 'hover:bg-base-content/[0.04]'"
                        @click="openPane('catalog')">
                        <span class="flex h-8 w-8 items-center justify-center rounded-lg bg-base-content/[0.05]">
                            <svg
                                viewBox="0 0 24 24"
                                class="h-4 w-4"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="1.7"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true">
                                <path d="M4 5.5A1.5 1.5 0 0 1 5.5 4H19v14H5.5A1.5 1.5 0 0 0 4 19.5v-14Z" />
                                <path d="M4 19.5A1.5 1.5 0 0 0 5.5 21H19v-3M8.5 8h6M8.5 11.5h4" />
                            </svg>
                        </span>
                        <span class="flex-1 font-medium">权限目录</span>
                        <span class="num text-[12px] text-base-content/40">{{ permissions.length }}</span>
                    </button>
                    <button
                        type="button"
                        class="flex w-full items-center gap-3 rounded-lg px-2.5 py-2 text-left text-[14px] transition-colors"
                        :class="pane === 'simulate' ? 'bg-primary/[0.08] text-primary' : 'hover:bg-base-content/[0.04]'"
                        @click="openPane('simulate')">
                        <span class="flex h-8 w-8 items-center justify-center rounded-lg bg-base-content/[0.05]">
                            <svg
                                viewBox="0 0 24 24"
                                class="h-4 w-4"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="1.7"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true">
                                <path
                                    d="M9.5 3.5h5M10.5 3.5v5.2L5.2 17.6A2 2 0 0 0 6.9 20.5h10.2a2 2 0 0 0 1.7-2.9l-5.3-8.9V3.5" />
                                <path d="M7.5 14.5h9" />
                            </svg>
                        </span>
                        <span class="flex-1 font-medium">策略评估</span>
                    </button>
                </div>
            </aside>

            <!-- 右侧：权限组详情 -->
            <div
                v-if="pane === 'group' && selectedGroup"
                :key="selectedGroup.id"
                class="rise flex min-w-0 flex-col gap-4">
                <section class="panel overflow-hidden">
                    <div class="flex flex-wrap items-start gap-4 px-5 pt-5 pb-4">
                        <span
                            class="flex h-12 w-12 shrink-0 items-center justify-center rounded-xl text-[18px] font-semibold"
                            :class="groupTone(selectedGroup)">
                            {{ initial(selectedGroup.name) }}
                        </span>
                        <div class="min-w-0 flex-1">
                            <div class="flex flex-wrap items-center gap-2">
                                <h2 class="text-[19px] leading-7 font-semibold">{{ selectedGroup.name }}</h2>
                                <span
                                    class="rounded-md px-1.5 py-0.5 text-[12px] font-medium"
                                    :class="
                                        selectedGroup.is_admin
                                            ? 'bg-primary/10 text-primary'
                                            : 'bg-base-content/[0.06] text-base-content/65'
                                    ">
                                    {{ selectedGroup.is_admin ? '管理员组' : '前台用户组' }}
                                </span>
                                <span
                                    v-if="selectedGroup.is_system"
                                    class="rounded-md bg-base-content/[0.06] px-1.5 py-0.5 text-[12px] text-base-content/65">
                                    内置
                                </span>
                                <span
                                    class="inline-flex items-center gap-1.5 rounded-md px-1.5 py-0.5 text-[12px] font-medium"
                                    :class="
                                        selectedGroup.enabled ? 'bg-success/10 text-success' : 'bg-error/10 text-error'
                                    ">
                                    <span
                                        class="dot !h-1.5 !w-1.5"
                                        :class="selectedGroup.enabled ? 'bg-success' : 'bg-error'" />
                                    {{ selectedGroup.enabled ? '已启用' : '已停用' }}
                                </span>
                            </div>
                            <p class="mt-1 text-[13px] leading-relaxed text-base-content/55">
                                <code class="font-mono text-[12.5px] text-base-content/45">
                                    {{ selectedGroup.slug }}
                                </code>
                                <span class="mx-1.5 text-base-content/25">·</span>
                                {{ selectedGroup.description || '暂无说明' }}
                            </p>
                        </div>
                        <div class="flex shrink-0 items-center gap-1.5 max-xl:w-full max-xl:justify-end">
                            <button
                                type="button"
                                class="btn btn-sm h-9 min-h-9 gap-1.5 border-base-300 bg-base-100 px-3 text-[13px] font-normal shadow-none hover:bg-base-200"
                                @click="testGroup(selectedGroup)">
                                <svg
                                    viewBox="0 0 24 24"
                                    class="h-3.5 w-3.5"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="1.8"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    aria-hidden="true">
                                    <path d="M7 5.5v13l11-6.5-11-6.5Z" />
                                </svg>
                                测试
                            </button>
                            <button
                                v-if="canWrite && !selectedGroup.is_system"
                                type="button"
                                class="btn btn-sm h-9 min-h-9 border-base-300 bg-base-100 px-3 text-[13px] font-normal text-error shadow-none hover:border-error/40 hover:bg-error/10 disabled:border-base-300 disabled:bg-base-100"
                                :disabled="selectedGroup.user_count > 0"
                                :title="selectedGroup.user_count > 0 ? '请先转移组内成员' : '删除权限组'"
                                @click="handleDeleteGroup(selectedGroup)">
                                删除
                            </button>
                            <button
                                v-if="canWrite"
                                type="button"
                                class="btn btn-primary btn-sm h-9 min-h-9 px-4 text-[13px]"
                                @click="openEditGroup(selectedGroup)">
                                编辑权限与策略
                            </button>
                        </div>
                    </div>
                    <dl class="grid grid-cols-2 gap-px border-t border-base-300/60 bg-base-300/60 sm:grid-cols-4">
                        <div class="bg-base-100 px-5 py-3">
                            <dt class="micro">成员</dt>
                            <dd class="num mt-1 text-[20px] leading-7 font-semibold">
                                {{ selectedGroup.user_count }}
                                <span class="ml-1 text-[12.5px] font-normal text-base-content/45">人</span>
                            </dd>
                        </div>
                        <div class="bg-base-100 px-5 py-3">
                            <dt class="micro">允许</dt>
                            <dd class="num mt-1 text-[20px] leading-7 font-semibold text-success">
                                {{ countEffect(selectedGroup, 'allow') }}
                                <span class="ml-1 text-[12.5px] font-normal text-base-content/45">
                                    / {{ permissions.length }}
                                </span>
                            </dd>
                        </div>
                        <div class="bg-base-100 px-5 py-3">
                            <dt class="micro">拒绝</dt>
                            <dd
                                class="num mt-1 text-[20px] leading-7 font-semibold"
                                :class="countEffect(selectedGroup, 'deny') ? 'text-error' : 'text-base-content/35'">
                                {{ countEffect(selectedGroup, 'deny') }}
                            </dd>
                        </div>
                        <div class="bg-base-100 px-5 py-3">
                            <dt class="micro">条件策略</dt>
                            <dd
                                class="num mt-1 text-[20px] leading-7 font-semibold"
                                :class="selectedGroup.policies.length ? '' : 'text-base-content/35'">
                                {{ selectedGroup.policies.length }}
                            </dd>
                        </div>
                    </dl>
                </section>

                <!-- 权限明细 -->
                <section class="panel overflow-hidden">
                    <header
                        class="flex flex-wrap items-center justify-between gap-2 border-b border-base-300/60 px-5 py-3">
                        <h3 class="text-[15px] font-semibold">权限</h3>
                        <div class="flex items-center gap-3.5 text-[12px] text-base-content/55">
                            <span class="inline-flex items-center gap-1.5">
                                <span class="state state-allow">
                                    <svg
                                        viewBox="0 0 16 16"
                                        fill="none"
                                        stroke="currentColor"
                                        stroke-width="2"
                                        stroke-linecap="round"
                                        stroke-linejoin="round">
                                        <path d="m4.5 8.2 2.3 2.3 4.7-4.9" />
                                    </svg>
                                </span>
                                允许
                            </span>
                            <span class="inline-flex items-center gap-1.5">
                                <span class="state state-deny">
                                    <svg
                                        viewBox="0 0 16 16"
                                        fill="none"
                                        stroke="currentColor"
                                        stroke-width="2"
                                        stroke-linecap="round">
                                        <path d="M5 8h6" />
                                    </svg>
                                </span>
                                拒绝
                            </span>
                            <span class="inline-flex items-center gap-1.5">
                                <span class="state state-none" />
                                未授予
                            </span>
                        </div>
                    </header>
                    <div class="gap-8 px-5 pt-4 pb-1 xl:columns-2">
                        <div v-for="[cat, list] in selectedCategories" :key="cat" class="mb-4 break-inside-avoid">
                            <div class="mb-1.5 flex items-center justify-between">
                                <span class="micro">{{ categoryLabel(cat) }}</span>
                                <span class="num text-[12px] text-base-content/40">
                                    {{ grantedIn(list) }} / {{ list.length }}
                                </span>
                            </div>
                            <ul
                                class="divide-y divide-base-300/50 overflow-hidden rounded-lg border border-base-300/70">
                                <li
                                    v-for="p in list"
                                    :key="p.code"
                                    class="flex items-center gap-3 px-3 py-2"
                                    :class="selectedGrants.get(p.code) === 'deny' ? 'bg-error/[0.035]' : ''">
                                    <span
                                        class="state"
                                        :class="{
                                            'state-allow': selectedGrants.get(p.code) === 'allow',
                                            'state-deny': selectedGrants.get(p.code) === 'deny',
                                            'state-none': !selectedGrants.has(p.code),
                                        }">
                                        <svg
                                            v-if="selectedGrants.get(p.code) === 'allow'"
                                            viewBox="0 0 16 16"
                                            fill="none"
                                            stroke="currentColor"
                                            stroke-width="2"
                                            stroke-linecap="round"
                                            stroke-linejoin="round">
                                            <path d="m4.5 8.2 2.3 2.3 4.7-4.9" />
                                        </svg>
                                        <svg
                                            v-else-if="selectedGrants.get(p.code) === 'deny'"
                                            viewBox="0 0 16 16"
                                            fill="none"
                                            stroke="currentColor"
                                            stroke-width="2"
                                            stroke-linecap="round">
                                            <path d="M5 8h6" />
                                        </svg>
                                    </span>
                                    <div
                                        class="flex min-w-0 flex-1 items-baseline gap-3"
                                        :title="p.description || undefined">
                                        <span
                                            class="shrink-0 text-[13.5px]"
                                            :class="
                                                selectedGrants.has(p.code)
                                                    ? 'text-base-content'
                                                    : 'text-base-content/45'
                                            ">
                                            {{ p.name }}
                                        </span>
                                        <code
                                            class="ml-auto min-w-0 truncate text-right font-mono text-[11.5px] text-base-content/40">
                                            {{ p.code }}
                                        </code>
                                    </div>
                                    <span
                                        v-if="selectedGrants.get(p.code) === 'deny'"
                                        class="shrink-0 rounded px-1.5 py-0.5 text-[11.5px] font-medium text-error">
                                        显式拒绝
                                    </span>
                                </li>
                            </ul>
                        </div>
                    </div>
                </section>

                <div
                    class="grid grid-cols-1 items-start gap-4"
                    :class="canReadUsers ? 'xl:grid-cols-[minmax(0,1fr)_320px]' : ''">
                    <!-- 条件策略 -->
                    <section class="panel overflow-hidden">
                        <header class="border-b border-base-300/60 px-5 py-3">
                            <div class="flex items-center gap-2">
                                <h3 class="text-[15px] font-semibold">条件策略</h3>
                                <span
                                    class="num rounded-full bg-base-content/[0.06] px-1.5 text-[12px] text-base-content/55">
                                    {{ selectedGroup.policies.length }}
                                </span>
                            </div>
                            <p class="mt-0.5 text-[12.5px] text-base-content/50">
                                在上面的授权之外按条件追加允许或拒绝；任何一条拒绝都优先于允许。
                            </p>
                        </header>
                        <ul v-if="selectedGroup.policies.length > 0" class="divide-y divide-base-300/50">
                            <li v-for="(st, i) in selectedGroup.policies" :key="i" class="flex gap-4 px-5 py-3.5">
                                <span
                                    class="mt-0.5 inline-flex h-6 shrink-0 items-center gap-1 rounded-md px-2 text-[12px] font-semibold"
                                    :class="
                                        st.effect === 'deny' ? 'bg-error/10 text-error' : 'bg-success/10 text-success'
                                    ">
                                    {{ st.effect === 'deny' ? '拒绝' : '允许' }}
                                </span>
                                <div
                                    class="grid min-w-0 flex-1 grid-cols-[3.5rem_minmax(0,1fr)] gap-x-2 gap-y-1.5 text-[13px]">
                                    <span class="leading-6 text-base-content/45">操作</span>
                                    <div class="flex flex-wrap gap-1">
                                        <code
                                            v-for="a in wildcard(st.actions, '全部操作')"
                                            :key="a"
                                            class="pill"
                                            :class="{ 'pill-text': a === '全部操作' }">
                                            {{ a }}
                                        </code>
                                    </div>
                                    <span class="leading-6 text-base-content/45">资源</span>
                                    <div class="flex flex-wrap gap-1">
                                        <code
                                            v-for="r in wildcard(st.resources, '全部资源')"
                                            :key="r"
                                            class="pill"
                                            :class="{ 'pill-text': r === '全部资源' }">
                                            {{ r }}
                                        </code>
                                    </div>
                                    <template v-if="conditionChips(st).length">
                                        <span class="leading-6 text-base-content/45">条件</span>
                                        <div class="flex flex-wrap gap-1">
                                            <span v-for="c in conditionChips(st)" :key="c.label" class="pill">
                                                <span class="font-sans text-base-content/45">{{ c.label }}</span>
                                                {{ c.value }}
                                            </span>
                                        </div>
                                    </template>
                                    <p v-if="st.description" class="col-span-2 text-[12.5px] text-base-content/50">
                                        {{ st.description }}
                                    </p>
                                </div>
                            </li>
                        </ul>
                        <p v-else class="px-5 py-6 text-center text-[13px] text-base-content/45">
                            没有条件策略，访问只由上面的授权决定。
                        </p>
                    </section>

                    <!-- 成员 -->
                    <section v-if="canReadUsers" class="panel overflow-hidden">
                        <header class="flex items-center justify-between border-b border-base-300/60 px-5 py-3">
                            <h3 class="text-[15px] font-semibold">成员</h3>
                            <RouterLink to="/admin/users/list" class="act !text-[12.5px]">用户管理 →</RouterLink>
                        </header>
                        <ul v-if="members.length > 0" class="max-h-72 divide-y divide-base-300/50 overflow-y-auto">
                            <li v-for="u in members" :key="u.id" class="flex items-center gap-2.5 px-5 py-2.5">
                                <span
                                    class="flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-[12px] font-semibold"
                                    :class="
                                        u.enabled
                                            ? 'bg-primary/12 text-primary'
                                            : 'bg-base-content/[0.06] text-base-content/45'
                                    ">
                                    {{ initial(u.display_name || u.username) }}
                                </span>
                                <div class="min-w-0 flex-1">
                                    <div class="truncate text-[13.5px]">{{ u.display_name || u.username }}</div>
                                    <div class="truncate text-[12px] text-base-content/45">{{ u.username }}</div>
                                </div>
                                <span v-if="!u.enabled" class="text-[12px] text-error">已禁用</span>
                            </li>
                        </ul>
                        <p v-else class="px-5 py-6 text-center text-[13px] text-base-content/45">这个组还没有成员</p>
                    </section>
                </div>
            </div>

            <!-- 右侧：权限目录 -->
            <section v-else-if="pane === 'catalog'" class="panel rise min-w-0 overflow-hidden">
                <header class="flex flex-wrap items-center gap-3 border-b border-base-300/60 px-5 py-3.5">
                    <div class="mr-auto min-w-0">
                        <h2 class="text-[16px] font-semibold">权限目录</h2>
                        <p class="mt-0.5 text-[12.5px] text-base-content/50">
                            系统中所有可授予的原子权限，右侧是授予了它的权限组。
                        </p>
                    </div>
                    <input
                        v-model="catalogQuery"
                        type="search"
                        class="input input-sm h-9 w-full text-[13.5px] sm:w-56"
                        placeholder="搜索名称 / 标识 / 说明" />
                    <button
                        v-if="canWrite"
                        type="button"
                        class="btn btn-primary btn-sm h-9 min-h-9 px-3.5 text-[13px] max-sm:w-full"
                        @click="permModalOpen = true">
                        + 新增权限
                    </button>
                </header>

                <div v-for="[cat, list] in catalogCategories" :key="cat">
                    <div class="flex items-center gap-2 border-b border-base-300/50 bg-base-content/[0.025] px-5 py-2">
                        <span class="micro">{{ permissionCategoryLabel(cat) }}</span>
                        <span class="num text-[12px] text-base-content/40">{{ list.length }}</span>
                    </div>
                    <ul class="divide-y divide-base-300/50 border-b border-base-300/50">
                        <li
                            v-for="p in list"
                            :key="p.id"
                            class="grid items-center gap-x-6 gap-y-1.5 px-5 py-3 md:grid-cols-[minmax(0,15rem)_minmax(0,1fr)_auto]">
                            <div class="min-w-0">
                                <div class="flex items-center gap-1.5">
                                    <span class="truncate text-[14px] font-medium">{{ p.name }}</span>
                                    <span
                                        v-if="!p.is_system"
                                        class="rounded bg-warning/15 px-1 text-[11px] font-medium text-warning">
                                        自定义
                                    </span>
                                </div>
                                <code class="block truncate font-mono text-[12px] text-base-content/45">
                                    {{ p.code }}
                                </code>
                            </div>
                            <p class="text-[13px] leading-relaxed text-base-content/60">{{ p.description || '—' }}</p>
                            <div class="flex items-center gap-3 md:justify-end">
                                <div class="flex flex-wrap gap-1">
                                    <button
                                        v-for="h in holdersOf(p.code)"
                                        :key="h.group.id"
                                        type="button"
                                        class="flex h-6 items-center gap-1 rounded-md px-1.5 text-[12px] transition-colors"
                                        :class="
                                            h.effect === 'deny'
                                                ? 'bg-error/10 text-error hover:bg-error/15'
                                                : 'bg-base-content/[0.06] text-base-content/70 hover:bg-base-content/10'
                                        "
                                        :title="`${h.group.name}：${h.effect === 'deny' ? '拒绝' : '允许'}`"
                                        @click="selectGroup(h.group)">
                                        <span v-if="h.effect === 'deny'" class="font-semibold">✕</span>
                                        {{ h.group.name }}
                                    </button>
                                    <span
                                        v-if="holdersOf(p.code).length === 0"
                                        class="text-[12px] text-base-content/35">
                                        未授予任何组
                                    </span>
                                </div>
                                <button
                                    v-if="!p.is_system && canWrite"
                                    type="button"
                                    class="act shrink-0 !text-[12.5px] text-error hover:!bg-error/10 hover:!text-error"
                                    @click="handleDeletePermission(p)">
                                    删除
                                </button>
                            </div>
                        </li>
                    </ul>
                </div>
                <p
                    v-if="catalogCategories.length === 0"
                    class="px-5 py-10 text-center text-[13px] text-base-content/45">
                    {{ catalogQuery ? '没有匹配的权限' : '权限目录为空' }}
                </p>
            </section>

            <!-- 右侧：策略评估 -->
            <div v-else-if="pane === 'simulate'" class="rise flex min-w-0 flex-col gap-4">
                <section class="panel overflow-hidden">
                    <header
                        class="flex flex-wrap items-center justify-between gap-3 border-b border-base-300/60 px-5 py-3.5">
                        <div class="min-w-0">
                            <h2 class="text-[16px] font-semibold">策略评估</h2>
                            <p class="mt-0.5 text-[12.5px] text-base-content/50">
                                模拟一次请求，查看 PBAC 会允许还是拒绝，以及命中的规则。
                            </p>
                        </div>
                        <div class="flex rounded-lg bg-base-content/[0.06] p-0.5 text-[12.5px]">
                            <button
                                v-for="m in [
                                    { id: 'user', label: '按用户' },
                                    { id: 'group', label: '按权限组' },
                                ] as const"
                                :key="m.id"
                                type="button"
                                class="rounded-md px-3 py-1 transition-colors"
                                :class="
                                    simMode === m.id
                                        ? 'bg-base-100 font-medium text-base-content shadow-sm'
                                        : 'text-base-content/55 hover:text-base-content'
                                "
                                @click="simMode = m.id">
                                {{ m.label }}
                            </button>
                        </div>
                    </header>

                    <form
                        class="grid grid-cols-1 gap-x-3 gap-y-3.5 px-5 py-4 sm:grid-cols-2 lg:grid-cols-4"
                        @submit.prevent="runSimulator">
                        <div>
                            <label class="field-label">{{ simMode === 'user' ? '用户' : '权限组' }}</label>
                            <Select
                                v-if="simMode === 'user'"
                                v-model="simUserId"
                                size="md"
                                class="w-full"
                                :options="simUserOptions"
                                placeholder="选择用户" />
                            <Select
                                v-else
                                v-model="simGroupId"
                                size="md"
                                class="w-full"
                                :options="simGroupOptions"
                                placeholder="选择权限组" />
                        </div>
                        <div>
                            <label class="field-label">操作 Action</label>
                            <input
                                v-model="simAction"
                                list="pbac-action-list"
                                type="text"
                                class="input input-sm h-9 w-full font-mono text-[13px]"
                                placeholder="machines:write" />
                            <datalist id="pbac-action-list">
                                <option v-for="p in permissions" :key="p.code" :value="p.code">{{ p.name }}</option>
                            </datalist>
                        </div>
                        <div>
                            <label class="field-label">资源 Resource</label>
                            <input
                                v-model="simResource"
                                type="text"
                                class="input input-sm h-9 w-full font-mono text-[13px]"
                                placeholder="machines" />
                        </div>
                        <div>
                            <label class="field-label">范围 Scope</label>
                            <Select v-model="simScope" size="md" class="w-full" :options="scopeOptions" />
                        </div>
                        <div>
                            <label class="field-label">
                                地区
                                <span class="font-normal normal-case text-base-content/40">可选</span>
                            </label>
                            <input
                                v-model="simRegion"
                                type="text"
                                class="input input-sm h-9 w-full font-mono text-[13px] uppercase"
                                placeholder="HK" />
                        </div>
                        <div>
                            <label class="field-label">
                                资源 ID
                                <span class="font-normal normal-case text-base-content/40">可选</span>
                            </label>
                            <input
                                v-model="simResourceId"
                                type="text"
                                class="input input-sm h-9 w-full font-mono text-[13px]"
                                placeholder="hk-01" />
                        </div>
                        <div>
                            <label class="field-label">
                                客户端 IP
                                <span class="font-normal normal-case text-base-content/40">可选</span>
                            </label>
                            <input
                                v-model="simClientIp"
                                type="text"
                                class="input input-sm h-9 w-full font-mono text-[13px]"
                                placeholder="10.0.0.1" />
                        </div>
                        <div class="flex items-end">
                            <button
                                type="submit"
                                class="btn btn-primary btn-sm h-9 min-h-9 w-full text-[13.5px]"
                                :disabled="simRunning">
                                <span v-if="simRunning" class="loading loading-spinner loading-xs" />
                                执行评估
                            </button>
                        </div>
                    </form>

                    <div
                        v-if="simLatest"
                        :key="simLatest.id"
                        class="rise flex items-start gap-4 border-t px-5 py-4"
                        :class="
                            simLatest.result.allowed
                                ? 'border-success/20 bg-success/[0.06]'
                                : 'border-error/20 bg-error/[0.06]'
                        ">
                        <span
                            class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full"
                            :class="simLatest.result.allowed ? 'bg-success/15 text-success' : 'bg-error/15 text-error'">
                            <svg
                                v-if="simLatest.result.allowed"
                                viewBox="0 0 24 24"
                                class="h-5 w-5"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2.2"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true">
                                <path d="m6 12.5 4 4 8-9" />
                            </svg>
                            <svg
                                v-else
                                viewBox="0 0 24 24"
                                class="h-5 w-5"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2.2"
                                stroke-linecap="round"
                                aria-hidden="true">
                                <path d="M7 7l10 10M17 7 7 17" />
                            </svg>
                        </span>
                        <div class="min-w-0">
                            <div
                                class="text-[16px] font-semibold"
                                :class="simLatest.result.allowed ? 'text-success' : 'text-error'">
                                {{ simLatest.result.allowed ? '允许' : '拒绝' }}
                                <span class="ml-1 font-mono text-[12px] font-medium opacity-70">
                                    {{ simLatest.result.allowed ? 'ALLOW' : 'DENY' }}
                                </span>
                            </div>
                            <p class="mt-0.5 text-[13.5px] text-base-content/75">{{ simLatest.result.reason }}</p>
                            <p class="mt-1 font-mono text-[12px] break-all text-base-content/45">
                                <span class="font-sans">{{ simLatest.target }}</span>
                                → {{ simLatest.action }} on {{ simLatest.resource }}
                                <template v-if="simLatest.extras.length">· {{ simLatest.extras.join(' ') }}</template>
                            </p>
                        </div>
                    </div>
                </section>

                <section v-if="simHistory.length > 1" class="panel overflow-hidden">
                    <header class="border-b border-base-300/60 px-5 py-3">
                        <h3 class="text-[15px] font-semibold">最近评估</h3>
                    </header>
                    <ul class="divide-y divide-base-300/50">
                        <li
                            v-for="r in simHistory.slice(1)"
                            :key="r.id"
                            class="flex items-center gap-3 px-5 py-2.5 text-[13px]">
                            <span
                                class="w-10 shrink-0 rounded px-1.5 py-0.5 text-center text-[12px] font-semibold"
                                :class="r.result.allowed ? 'bg-success/10 text-success' : 'bg-error/10 text-error'">
                                {{ r.result.allowed ? '允许' : '拒绝' }}
                            </span>
                            <span class="shrink-0 font-medium">{{ r.target }}</span>
                            <code
                                class="min-w-0 flex-1 truncate font-mono text-[12.5px] text-base-content/60"
                                :title="r.result.reason">
                                {{ r.action }} on {{ r.resource }}
                                <template v-if="r.extras.length">· {{ r.extras.join(' ') }}</template>
                            </code>
                            <span class="num shrink-0 text-[12px] text-base-content/40">{{ clock(r.at) }}</span>
                        </li>
                    </ul>
                </section>
            </div>
        </main>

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

<style scoped>
.state {
    display: inline-flex;
    width: 18px;
    height: 18px;
    flex: none;
    align-items: center;
    justify-content: center;
    border-radius: 999px;
}
.state svg {
    width: 12px;
    height: 12px;
}
.state-allow {
    background-color: color-mix(in oklab, var(--color-success) 16%, transparent);
    color: var(--color-success);
}
.state-deny {
    background-color: color-mix(in oklab, var(--color-error) 16%, transparent);
    color: var(--color-error);
}
.state-none {
    border: 1.5px dashed color-mix(in oklab, var(--color-base-content) 22%, transparent);
}
.pill {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    min-height: 1.5rem;
    padding: 0 0.5rem;
    border-radius: 0.375rem;
    background-color: color-mix(in oklab, var(--color-base-content) 5%, transparent);
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 12.5px;
    color: color-mix(in oklab, var(--color-base-content) 82%, transparent);
}
.pill-text {
    font-family: var(--font-sans);
}
</style>
