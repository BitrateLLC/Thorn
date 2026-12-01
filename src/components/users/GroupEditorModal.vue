<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type {
    CreateGroupReq,
    PermissionGrant,
    PermissionGroupView,
    PermissionView,
    PolicyEffect,
    PolicyStatement,
    UpdateGroupReq,
} from '../../shared/api/models'
import ModalShell from '../layout/ModalShell.vue'

interface EditableStatement {
    effect: PolicyEffect
    actionsText: string
    resourcesText: string
    scopesText: string
    regionsText: string
    resourceIdsText: string
    ipPrefixesText: string
    description: string
}

const props = defineProps<{
    open: boolean
    editing: PermissionGroupView | null
    permissions: PermissionView[]
    saving: boolean
}>()

const emit = defineEmits<{
    (e: 'close'): void
    (e: 'create', payload: CreateGroupReq): void
    (e: 'update', id: number, payload: UpdateGroupReq): void
}>()

const slug = ref('')
const name = ref('')
const description = ref('')
const isAdmin = ref(false)
const enabled = ref(true)
const grantState = ref<Record<string, '' | PolicyEffect>>({})
const statements = ref<EditableStatement[]>([])
const error = ref('')

const groupedPermissions = computed(() => {
    const map = new Map<string, PermissionView[]>()
    for (const p of props.permissions) {
        const list = map.get(p.category) ?? []
        list.push(p)
        map.set(p.category, list)
    }
    return Array.from(map.entries())
})

const categoryLabels: Record<string, string> = {
    access: '访问控制',
    infrastructure: '基础设施（机器 / 节点 / 日志）',
    iam: '用户与权限管理',
    custom: '自定义权限',
}

function splitCsv(raw: string): string[] {
    return raw
        .split(',')
        .map((s) => s.trim())
        .filter(Boolean)
}

watch(
    () => [props.open, props.editing] as const,
    ([isOpen, item]) => {
        if (!isOpen) return
        error.value = ''
        const map: Record<string, '' | PolicyEffect> = {}
        if (item) {
            slug.value = item.slug
            name.value = item.name
            description.value = item.description
            isAdmin.value = item.is_admin
            enabled.value = item.enabled
            for (const g of item.grants) {
                map[g.code] = g.effect
            }
            statements.value = item.policies.map((s) => ({
                effect: s.effect,
                actionsText: s.actions.join(', '),
                resourcesText: (s.resources?.length ? s.resources : ['*']).join(', '),
                scopesText: (s.conditions?.scopes ?? []).join(', '),
                regionsText: (s.conditions?.regions ?? []).join(', '),
                resourceIdsText: (s.conditions?.resource_ids ?? []).join(', '),
                ipPrefixesText: (s.conditions?.ip_prefixes ?? []).join(', '),
                description: s.description ?? '',
            }))
        } else {
            slug.value = ''
            name.value = ''
            description.value = ''
            isAdmin.value = false
            enabled.value = true
            map['portal:access'] = 'allow'
            map['portal:profile'] = 'allow'
            statements.value = []
        }
        grantState.value = map
    },
    { immediate: true },
)

function setGrant(code: string, next: '' | PolicyEffect) {
    grantState.value = { ...grantState.value, [code]: next }
}

function addStatement() {
    statements.value.push({
        effect: 'allow',
        actionsText: 'machines:read',
        resourcesText: 'machines',
        scopesText: 'admin',
        regionsText: '',
        resourceIdsText: '',
        ipPrefixesText: '',
        description: '',
    })
}

function removeStatement(idx: number) {
    statements.value.splice(idx, 1)
}

function submit() {
    error.value = ''
    if (!props.editing && !slug.value.trim()) {
        error.value = '请输入权限组标识（如 region-ops）'
        return
    }
    if (!name.value.trim()) {
        error.value = '请输入权限组名称'
        return
    }

    const grants: PermissionGrant[] = Object.entries(grantState.value)
        .filter(([, effect]) => effect === 'allow' || effect === 'deny')
        .map(([code, effect]) => ({ code, effect: effect as PolicyEffect }))

    const policies: PolicyStatement[] = []
    for (let i = 0; i < statements.value.length; i++) {
        const s = statements.value[i]
        const actions = splitCsv(s.actionsText)
        if (actions.length === 0) {
            error.value = `第 ${i + 1} 条 PBAC 策略至少需要填写一个 action（如 machines:*）`
            return
        }
        const resources = splitCsv(s.resourcesText)
        const scopes = splitCsv(s.scopesText)
        const regions = splitCsv(s.regionsText)
        const resource_ids = splitCsv(s.resourceIdsText)
        const ip_prefixes = splitCsv(s.ipPrefixesText)
        const hasCond = scopes.length > 0 || regions.length > 0 || resource_ids.length > 0 || ip_prefixes.length > 0
        policies.push({
            effect: s.effect,
            actions,
            resources: resources.length > 0 ? resources : ['*'],
            conditions: hasCond
                ? {
                      ...(scopes.length ? { scopes } : {}),
                      ...(regions.length ? { regions } : {}),
                      ...(resource_ids.length ? { resource_ids } : {}),
                      ...(ip_prefixes.length ? { ip_prefixes } : {}),
                  }
                : undefined,
            description: s.description.trim() || undefined,
        })
    }

    if (props.editing) {
        emit('update', props.editing.id, {
            name: name.value.trim(),
            description: description.value.trim(),
            is_admin: isAdmin.value,
            enabled: enabled.value,
            grants,
            policies,
        })
        return
    }

    emit('create', {
        slug: slug.value.trim().toLowerCase(),
        name: name.value.trim(),
        description: description.value.trim(),
        is_admin: isAdmin.value,
        enabled: enabled.value,
        grants,
        policies,
    })
}
</script>

<template>
    <ModalShell
        :open="open"
        :title="editing ? `配置权限组 · ${editing.name}` : '创建 PBAC 权限组'"
        subtitle="显式拒绝 (Deny) 优先于允许 (Allow)，未命中任何策略时默认拒绝"
        width="max-w-3xl"
        @close="emit('close')">
        <div v-if="error" class="mb-3 flex items-start gap-2 rounded-lg bg-error/10 px-3 py-2 text-[11.5px] text-error">
            <span class="dot dot-error mt-1.5" />
            {{ error }}
        </div>

        <form id="group-editor-form" class="flex flex-col gap-5" @submit.prevent="submit">
            <!-- 基本属性 -->
            <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div>
                    <label class="field-label" for="g-slug">权限组标识 (Slug)</label>
                    <input
                        id="g-slug"
                        v-model="slug"
                        type="text"
                        class="input input-sm num w-full"
                        placeholder="hk-operators"
                        :disabled="Boolean(editing)"
                        required />
                </div>
                <div>
                    <label class="field-label" for="g-name">权限组名称</label>
                    <input
                        id="g-name"
                        v-model="name"
                        type="text"
                        class="input input-sm w-full"
                        placeholder="香港区运维组"
                        required />
                </div>
            </div>

            <div>
                <label class="field-label" for="g-desc">说明</label>
                <input
                    id="g-desc"
                    v-model="description"
                    type="text"
                    class="input input-sm w-full"
                    placeholder="描述该权限组适用的人员与职责边界" />
            </div>

            <div class="flex flex-wrap gap-5">
                <label class="flex cursor-pointer items-center gap-2">
                    <input
                        v-model="isAdmin"
                        type="checkbox"
                        class="checkbox checkbox-xs checkbox-primary"
                        :disabled="editing?.slug === 'administrators'" />
                    <span class="text-[12.5px] font-medium">管理员权限组（允许通过后台登录校验）</span>
                </label>
                <label class="flex cursor-pointer items-center gap-2">
                    <input
                        v-model="enabled"
                        type="checkbox"
                        class="checkbox checkbox-xs checkbox-primary"
                        :disabled="editing?.slug === 'administrators'" />
                    <span class="text-[12.5px]">启用该权限组</span>
                </label>
            </div>

            <!-- 原子权限三态矩阵 -->
            <div>
                <div class="mb-2 flex items-center gap-2">
                    <span class="micro">原子权限授予（未设置 / 允许 / 显式拒绝）</span>
                    <span class="h-px flex-1 bg-base-300/60" />
                </div>
                <div class="flex flex-col gap-3">
                    <div v-for="[cat, list] in groupedPermissions" :key="cat" class="rounded-lg bg-base-200/50 p-3">
                        <div class="mb-2 text-[11px] font-semibold text-base-content/70">
                            {{ categoryLabels[cat] ?? cat }}
                        </div>
                        <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
                            <div
                                v-for="perm in list"
                                :key="perm.code"
                                class="flex items-center justify-between gap-2 rounded-md bg-base-100/40 px-2.5 py-1.5">
                                <div class="min-w-0">
                                    <div class="truncate text-[12px] font-medium">{{ perm.name }}</div>
                                    <div class="num truncate text-[10.5px] text-base-content/55">{{ perm.code }}</div>
                                </div>
                                <div class="flex shrink-0 rounded bg-base-200/80 p-0.5 text-[10.5px]">
                                    <button
                                        type="button"
                                        class="rounded px-1.5 py-0.5 transition-colors"
                                        :class="
                                            !grantState[perm.code]
                                                ? 'bg-base-300/90 text-base-content'
                                                : 'text-base-content/50 hover:text-base-content'
                                        "
                                        @click="setGrant(perm.code, '')">
                                        默认
                                    </button>
                                    <button
                                        type="button"
                                        class="rounded px-1.5 py-0.5 transition-colors"
                                        :class="
                                            grantState[perm.code] === 'allow'
                                                ? 'bg-success/20 font-medium text-success'
                                                : 'text-base-content/50 hover:text-success'
                                        "
                                        @click="setGrant(perm.code, 'allow')">
                                        允许
                                    </button>
                                    <button
                                        type="button"
                                        class="rounded px-1.5 py-0.5 transition-colors"
                                        :class="
                                            grantState[perm.code] === 'deny'
                                                ? 'bg-error/20 font-medium text-error'
                                                : 'text-base-content/50 hover:text-error'
                                        "
                                        @click="setGrant(perm.code, 'deny')">
                                        拒绝
                                    </button>
                                </div>
                            </div>
                        </div>
                    </div>
                </div>
            </div>

            <!-- PBAC 高级策略规则 -->
            <div>
                <div class="mb-2 flex items-center gap-2">
                    <span class="micro">PBAC 条件策略规则（支持通配符与上下文条件）</span>
                    <span class="h-px flex-1 bg-base-300/60" />
                    <button
                        type="button"
                        class="btn btn-ghost btn-xs h-6 min-h-6 px-2 text-[11px] text-primary"
                        @click="addStatement">
                        + 添加策略
                    </button>
                </div>

                <div v-if="statements.length === 0" class="sub rounded-lg bg-base-200/40 px-3 py-3 text-center">
                    暂无附加策略规则，可点击右上角添加通配符或区域/IP 条件策略。
                </div>

                <div v-else class="flex flex-col gap-3">
                    <div
                        v-for="(stmt, idx) in statements"
                        :key="idx"
                        class="rounded-lg border border-base-300/70 bg-base-200/45 p-3">
                        <div class="mb-2.5 flex items-center justify-between gap-2">
                            <div class="flex items-center gap-2">
                                <span class="num text-[11px] text-base-content/55">#{{ idx + 1 }}</span>
                                <select v-model="stmt.effect" class="select select-xs w-24">
                                    <option value="allow">Allow 允许</option>
                                    <option value="deny">Deny 拒绝</option>
                                </select>
                                <input
                                    v-model="stmt.description"
                                    type="text"
                                    class="input input-xs w-48 sm:w-64"
                                    placeholder="策略说明（可选）" />
                            </div>
                            <button
                                type="button"
                                class="act text-error hover:bg-error/10 hover:text-error"
                                @click="removeStatement(idx)">
                                移除
                            </button>
                        </div>

                        <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
                            <div>
                                <label class="field-label">Actions（逗号分隔，支持 `*`）</label>
                                <input
                                    v-model="stmt.actionsText"
                                    type="text"
                                    class="input input-xs num w-full"
                                    placeholder="machines:*, nodes:read" />
                            </div>
                            <div>
                                <label class="field-label">Resources（逗号分隔，默认 `*`）</label>
                                <input
                                    v-model="stmt.resourcesText"
                                    type="text"
                                    class="input input-xs num w-full"
                                    placeholder="machines, nodes" />
                            </div>
                            <div>
                                <label class="field-label">条件 · Scopes（可选：admin, portal）</label>
                                <input
                                    v-model="stmt.scopesText"
                                    type="text"
                                    class="input input-xs num w-full"
                                    placeholder="留空不限" />
                            </div>
                            <div>
                                <label class="field-label">条件 · Regions（可选：HK, JP）</label>
                                <input
                                    v-model="stmt.regionsText"
                                    type="text"
                                    class="input input-xs num w-full"
                                    placeholder="留空不限" />
                            </div>
                            <div>
                                <label class="field-label">条件 · Resource IDs（可选，支持前缀 `*`）</label>
                                <input
                                    v-model="stmt.resourceIdsText"
                                    type="text"
                                    class="input input-xs num w-full"
                                    placeholder="hk-*" />
                            </div>
                            <div>
                                <label class="field-label">条件 · Client IP 前缀（可选）</label>
                                <input
                                    v-model="stmt.ipPrefixesText"
                                    type="text"
                                    class="input input-xs num w-full"
                                    placeholder="10.0., 192.168." />
                            </div>
                        </div>
                    </div>
                </div>
            </div>
        </form>

        <template #footer>
            <button class="btn btn-ghost btn-sm h-8 min-h-8 px-3 text-[12px] font-normal" @click="emit('close')">
                取消
            </button>
            <button
                type="submit"
                form="group-editor-form"
                class="btn btn-primary btn-sm h-8 min-h-8 px-3.5 text-[12px]"
                :disabled="saving">
                <span v-if="saving" class="loading loading-spinner loading-xs" />
                {{ editing ? '保存策略与权限' : '创建权限组' }}
            </button>
        </template>
    </ModalShell>
</template>
