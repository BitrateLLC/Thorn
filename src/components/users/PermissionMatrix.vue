<script setup lang="ts">
import { computed, useSlots } from 'vue'
import type { PermissionView, PolicyEffect } from '../../shared/api/models'
import { CRUD_ACTIONS, actionLabel, buildPermissionMatrix } from '../../shared/constants/permissions'

/**
 * 权限矩阵：行是资源，列是 查看 / 新增 / 修改 / 删除，其余（自定义）动作放在"其他"列。
 * editable 时点击格子在 未授予 → 允许 → 拒绝 之间切换，点击资源名整行允许或清空。
 * 传入 title / legend 插槽时，表头行同时充当所在面板的标题栏：左边是标题，右边是图例。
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
const slots = useSlots()
/** 只有自定义动作才会进"其他"列，没有时整列不显示（除非要放图例） */
const hasExtra = computed(() => sections.value.some((s) => s.rows.some((r) => r.extra.length > 0)))
const hasTrailing = computed(() => hasExtra.value || Boolean(slots.legend))

const ACTION_HINTS: Record<string, string> = {
    read: '查看：后台页面同时决定侧边栏是否显示该页面',
    create: '新增',
    update: '修改',
    delete: '删除',
}

const ACTION_ICONS: Record<string, string[]> = {
    read: [
        'M2.5 12s3.5-6.5 9.5-6.5 9.5 6.5 9.5 6.5-3.5 6.5-9.5 6.5S2.5 12 2.5 12Z',
        'M12 14.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5Z',
    ],
    create: ['M12 5v14M5 12h14'],
    update: ['M4 20h4l10-10-4-4L4 16v4Z', 'm14 6 4 4'],
    delete: ['M4.5 7h15M9.5 7V4.5h5V7M6.5 7l.8 12.5h9.4L17.5 7'],
}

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
    <div>
        <div class="overflow-x-auto">
            <table class="w-full min-w-[34rem] table-fixed border-separate border-spacing-0 text-[13px]">
                <!-- 资源列和"其他"列定宽比例，四个动作列平分剩余宽度，避免全部挤在左边 -->
                <colgroup>
                    <col class="w-[26%]" />
                    <col v-for="a in CRUD_ACTIONS" :key="a" />
                    <col v-if="hasTrailing" class="w-[22%]" />
                </colgroup>
                <thead>
                    <tr class="matrix-head" :class="$slots.title && 'matrix-head-panel'">
                        <th class="!text-left">
                            <slot name="title"><span class="sr-only">页面 / 资源</span></slot>
                        </th>
                        <th v-for="a in CRUD_ACTIONS" :key="a" :title="ACTION_HINTS[a]">
                            <span class="inline-flex items-center justify-center gap-1.5">
                                <svg
                                    viewBox="0 0 24 24"
                                    class="h-3.5 w-3.5 opacity-70"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="1.8"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    aria-hidden="true">
                                    <path v-for="(d, i) in ACTION_ICONS[a]" :key="i" :d="d" />
                                </svg>
                                {{ actionLabel(a) }}
                            </span>
                        </th>
                        <th v-if="$slots.legend" class="!text-right">
                            <slot name="legend" />
                        </th>
                        <th v-else-if="hasExtra" class="!pl-3 !text-left">
                            <span class="inline-flex items-center gap-1.5">
                                <svg
                                    viewBox="0 0 24 24"
                                    class="h-3.5 w-3.5 opacity-70"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="1.8"
                                    stroke-linecap="round"
                                    aria-hidden="true">
                                    <path d="M6 12h.01M12 12h.01M18 12h.01" />
                                </svg>
                                其他
                            </span>
                        </th>
                    </tr>
                </thead>
                <tbody v-for="section in sections" :key="section.category">
                    <tr class="section-head">
                        <td :colspan="hasTrailing ? 6 : 5" class="pt-4 pb-1.5">
                            <div class="flex items-center gap-2">
                                <span class="micro">{{ section.label }}</span>
                                <span class="h-px flex-1 bg-base-300/60" />
                                <span class="num text-[11.5px] text-base-content/40">
                                    {{ grantedCount(section.rows) }}
                                </span>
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
                            <span v-else class="na" title="该资源没有这个操作" />
                        </td>
                        <td v-if="hasTrailing" class="py-1 pl-3">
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
        <p class="mt-2.5 flex items-start gap-1.5 text-[12px] leading-relaxed text-base-content/50">
            <svg
                viewBox="0 0 24 24"
                class="mt-0.5 h-3.5 w-3.5 shrink-0"
                fill="none"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                aria-hidden="true">
                <circle cx="12" cy="12" r="8.5" />
                <path d="M12 11v5M12 8h.01" />
            </svg>
            <span>
                后台页面的「查看」同时决定侧边栏是否显示该页面；一级菜单在其下至少有一个可查看的页面时自动显示。
            </span>
        </p>
    </div>
</template>

<style scoped>
.matrix-head th {
    padding: 0.5rem 0;
    background-color: color-mix(in oklab, var(--color-base-content) 4%, transparent);
    color: color-mix(in oklab, var(--color-base-content) 62%, transparent);
    font-size: 12px;
    font-weight: 500;
    text-align: center;
}
.matrix-head th:first-child {
    border-radius: 8px 0 0 8px;
}
.matrix-head th:last-child {
    border-radius: 0 8px 8px 0;
}
/* 充当面板标题栏：不要灰底，底部一条分隔线 */
.matrix-head-panel th {
    padding: 0.8rem 0;
    background-color: transparent;
    border-bottom: 1px solid color-mix(in oklab, var(--color-base-300) 60%, transparent);
    border-radius: 0 !important;
}
.matrix-row td {
    border-top: 1px solid color-mix(in oklab, var(--color-base-300) 55%, transparent);
}
/* 分区标题自带分隔线，紧跟其后的第一行不再画上边框，避免双线 */
.section-head + .matrix-row td {
    border-top: 0;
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
/* 该资源没有这个动作：和格子同尺寸的占位，里面一条淡短横线，保证对齐 */
.na {
    display: inline-flex;
    width: 26px;
    height: 26px;
    align-items: center;
    justify-content: center;
    vertical-align: middle;
}
.na::before {
    content: '';
    width: 10px;
    height: 1.5px;
    border-radius: 1px;
    background-color: color-mix(in oklab, var(--color-base-content) 14%, transparent);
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
