<script setup lang="ts">
import { computed } from 'vue'
import type { PermissionView, PolicyEffect } from '../../shared/api/models'
import { CRUD_ACTIONS, actionLabel, buildPermissionMatrix } from '../../shared/constants/permissions'

/**
 * 权限矩阵：行是资源，列是 查看 / 新增 / 修改 / 删除，其余动作放在"其他"列。
 * editable 时点击格子在 未授予 → 允许 → 拒绝 之间切换，点击资源名整行允许或清空。
 */
const props = withDefaults(
    defineProps<{
        permissions: PermissionView[]
        grants: Record<string, '' | PolicyEffect | undefined>
        editable?: boolean
    }>(),
    { editable: false },
)

const emit = defineEmits<{
    (e: 'set', changes: Record<string, '' | PolicyEffect>): void
}>()

const sections = computed(() => buildPermissionMatrix(props.permissions))

function stateOf(code: string): '' | PolicyEffect {
    return props.grants[code] || ''
}

function nextState(current: '' | PolicyEffect): '' | PolicyEffect {
    return current === '' ? 'allow' : current === 'allow' ? 'deny' : ''
}

function cycle(p: PermissionView) {
    if (!props.editable) return
    emit('set', { [p.code]: nextState(stateOf(p.code)) })
}

function rowPermissions(row: { cells: Record<string, PermissionView | undefined>; extra: PermissionView[] }) {
    return [...CRUD_ACTIONS.map((a) => row.cells[a]), ...row.extra].filter((p): p is PermissionView => Boolean(p))
}

/** 整行：全部已允许则清空，否则全部设为允许 */
function toggleRow(row: { cells: Record<string, PermissionView | undefined>; extra: PermissionView[] }) {
    if (!props.editable) return
    const list = rowPermissions(row)
    const allAllowed = list.every((p) => stateOf(p.code) === 'allow')
    emit('set', Object.fromEntries(list.map((p) => [p.code, allAllowed ? '' : 'allow'])))
}

function titleOf(p: PermissionView) {
    const s = stateOf(p.code)
    const state = s === 'allow' ? '允许' : s === 'deny' ? '拒绝' : '未授予'
    return `${p.name}（${p.code}）：${state}${p.description ? `\n${p.description}` : ''}${props.editable ? '\n点击切换' : ''}`
}

function grantedCount(rows: { cells: Record<string, PermissionView | undefined>; extra: PermissionView[] }[]) {
    const all = rows.flatMap(rowPermissions)
    return `${all.filter((p) => stateOf(p.code) === 'allow').length} / ${all.length}`
}
</script>

<template>
    <div class="overflow-x-auto">
        <table class="w-full min-w-[30rem] border-separate border-spacing-0 text-[13px]">
            <thead>
                <tr class="text-[12px] text-base-content/50">
                    <th class="w-[9.5rem] pb-2 text-left font-medium">资源</th>
                    <th v-for="a in CRUD_ACTIONS" :key="a" class="w-16 pb-2 text-center font-medium">
                        {{ actionLabel(a) }}
                    </th>
                    <th class="pb-2 pl-3 text-left font-medium">其他</th>
                </tr>
            </thead>
            <tbody v-for="section in sections" :key="section.category">
                <tr>
                    <td colspan="6" class="pt-3 pb-1.5">
                        <div class="flex items-center gap-2">
                            <span class="micro">{{ section.label }}</span>
                            <span class="h-px flex-1 bg-base-300/60" />
                            <span class="num text-[11.5px] text-base-content/40">{{ grantedCount(section.rows) }}</span>
                        </div>
                    </td>
                </tr>
                <tr v-for="row in section.rows" :key="row.resource" class="matrix-row">
                    <td class="py-1 pr-2">
                        <button
                            v-if="editable"
                            type="button"
                            class="-ml-1.5 rounded-md px-1.5 py-1 text-left transition-colors hover:bg-base-content/[0.05]"
                            title="整行允许 / 清空"
                            @click="toggleRow(row)">
                            <span class="block text-[13.5px] font-medium">{{ row.label }}</span>
                            <code class="block font-mono text-[11px] text-base-content/40">{{ row.resource }}</code>
                        </button>
                        <div v-else class="py-1">
                            <span class="block text-[13.5px] font-medium">{{ row.label }}</span>
                            <code class="block font-mono text-[11px] text-base-content/40">{{ row.resource }}</code>
                        </div>
                    </td>
                    <td v-for="a in CRUD_ACTIONS" :key="a" class="py-1 text-center">
                        <component
                            :is="editable ? 'button' : 'span'"
                            v-if="row.cells[a]"
                            :type="editable ? 'button' : undefined"
                            class="cell"
                            :class="[`cell-${stateOf(row.cells[a]!.code) || 'none'}`, editable && 'cell-editable']"
                            :title="titleOf(row.cells[a]!)"
                            :aria-label="titleOf(row.cells[a]!)"
                            @click="cycle(row.cells[a]!)">
                            <svg
                                v-if="stateOf(row.cells[a]!.code) === 'allow'"
                                viewBox="0 0 16 16"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2.2"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true">
                                <path d="m4 8.4 2.6 2.6L12 5.4" />
                            </svg>
                            <svg
                                v-else-if="stateOf(row.cells[a]!.code) === 'deny'"
                                viewBox="0 0 16 16"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2.2"
                                stroke-linecap="round"
                                aria-hidden="true">
                                <path d="M5 5l6 6M11 5l-6 6" />
                            </svg>
                        </component>
                        <span v-else class="text-base-content/20" aria-hidden="true">·</span>
                    </td>
                    <td class="py-1 pl-3">
                        <div class="flex flex-wrap gap-1.5">
                            <component
                                :is="editable ? 'button' : 'span'"
                                v-for="p in row.extra"
                                :key="p.code"
                                :type="editable ? 'button' : undefined"
                                class="extra"
                                :class="[`extra-${stateOf(p.code) || 'none'}`, editable && 'cell-editable']"
                                :title="titleOf(p)"
                                @click="cycle(p)">
                                <span class="extra-mark" aria-hidden="true">
                                    {{ stateOf(p.code) === 'allow' ? '✓' : stateOf(p.code) === 'deny' ? '✕' : '' }}
                                </span>
                                {{ actionLabel(p.action || p.code.split(':')[1] || p.code) }}
                            </component>
                        </div>
                    </td>
                </tr>
            </tbody>
        </table>
    </div>
</template>

<style scoped>
.matrix-row td {
    border-top: 1px solid color-mix(in oklab, var(--color-base-300) 55%, transparent);
}
.cell {
    display: inline-flex;
    width: 26px;
    height: 26px;
    align-items: center;
    justify-content: center;
    border-radius: 7px;
    vertical-align: middle;
    transition:
        background-color 120ms ease,
        border-color 120ms ease,
        transform 120ms ease;
}
.cell svg {
    width: 14px;
    height: 14px;
}
.cell-none {
    border: 1.5px dashed color-mix(in oklab, var(--color-base-content) 20%, transparent);
}
.cell-allow {
    background-color: color-mix(in oklab, var(--color-success) 16%, transparent);
    color: var(--color-success);
}
.cell-deny {
    background-color: color-mix(in oklab, var(--color-error) 16%, transparent);
    color: var(--color-error);
}
.cell-editable {
    cursor: pointer;
}
.cell-editable:hover {
    transform: scale(1.08);
}
.cell-none.cell-editable:hover {
    border-color: color-mix(in oklab, var(--color-success) 55%, transparent);
}
.extra {
    display: inline-flex;
    height: 26px;
    align-items: center;
    gap: 0.3rem;
    border-radius: 7px;
    padding: 0 0.55rem 0 0.4rem;
    font-size: 12.5px;
    transition: background-color 120ms ease;
}
.extra-mark {
    display: inline-flex;
    width: 14px;
    height: 14px;
    align-items: center;
    justify-content: center;
    border-radius: 999px;
    font-size: 10px;
    font-weight: 700;
}
.extra-none {
    border: 1.5px dashed color-mix(in oklab, var(--color-base-content) 20%, transparent);
    color: color-mix(in oklab, var(--color-base-content) 55%, transparent);
}
.extra-none .extra-mark {
    border: 1.5px dashed color-mix(in oklab, var(--color-base-content) 25%, transparent);
}
.extra-allow {
    background-color: color-mix(in oklab, var(--color-success) 14%, transparent);
    color: var(--color-success);
}
.extra-deny {
    background-color: color-mix(in oklab, var(--color-error) 14%, transparent);
    color: var(--color-error);
}
</style>
