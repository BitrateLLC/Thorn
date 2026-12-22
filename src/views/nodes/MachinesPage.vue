<script setup lang="ts">
import { computed } from 'vue'
import MachineCard from '../../components/machines/MachineCard.vue'
import OverviewBar from '../../components/nodes/OverviewBar.vue'
import type { MachineView, OverviewResponse, UpgradeOverview } from '../../shared/api/models'
import { isUpgrading } from '../../shared/utils/upgrade'
import { useAuth } from '../../composables/useAuth'

/** 按钮级权限 */
const { hasPermission: can } = useAuth()

const props = defineProps<{
    machines: MachineView[]
    traffic: Record<string, { upBps: number; downBps: number }>
    overview: OverviewResponse | null
    upgrades: UpgradeOverview | null
    selectedMachineId: string | null
    busyMachineId: string | null
}>()

const emit = defineEmits<{
    (e: 'create'): void
    (e: 'upgrade'): void
    (e: 'select', machine: MachineView): void
    (e: 'open', machine: MachineView): void
    (e: 'edit', machine: MachineView): void
    (e: 'connect', machine: MachineView): void
    (e: 'sync', machine: MachineView): void
    (e: 'forceReport', machine: MachineView): void
    (e: 'delete', machine: MachineView): void
}>()

const upgradeById = computed(() => new Map(props.upgrades?.machines.map((u) => [u.machine_id, u])))
const outdatedCount = computed(() => props.upgrades?.machines.filter((u) => u.outdated).length ?? 0)
const upgrading = computed(() => props.upgrades?.machines.some(isUpgrading) ?? false)
</script>

<template>
    <main class="page-shell flex flex-1 flex-col gap-4 pt-4 pb-5">
        <OverviewBar class="rise" :overview="overview" :traffic="traffic" />

        <div class="mt-1 flex flex-wrap items-center justify-between gap-3">
            <div class="flex items-baseline gap-2">
                <span class="text-[14px] font-semibold">机器</span>
                <span class="num text-[13px] text-base-content/60">{{ machines.length }}</span>
            </div>
            <div class="flex items-center gap-2">
                <button
                    v-if="can('machines:update') && machines.length > 0"
                    class="btn btn-ghost btn-sm h-9 min-h-9 px-3 text-[13px] font-normal"
                    @click="emit('upgrade')">
                    <span v-if="upgrading" class="loading loading-spinner loading-xs text-primary" />
                    {{ upgrading ? '升级中' : '升级 Rose' }}
                    <span
                        v-if="!upgrading && outdatedCount > 0"
                        class="num rounded-full bg-primary/10 px-1.5 text-[12px] text-primary">
                        {{ outdatedCount }}
                    </span>
                </button>
                <button
                    v-if="can('machines:create')"
                    class="btn btn-primary btn-sm h-9 min-h-9 px-3.5 text-[13px]"
                    @click="emit('create')">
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
                    添加机器
                </button>
            </div>
        </div>

        <div v-if="machines.length > 0" class="grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-4">
            <MachineCard
                v-for="m in machines"
                :key="m.machine_id"
                :machine="m"
                :rate="traffic[m.machine_id] ?? null"
                :upgrade="upgradeById.get(m.machine_id) ?? null"
                :selected="selectedMachineId === m.machine_id"
                :busy="busyMachineId === m.machine_id"
                @select="emit('select', $event)"
                @open="emit('open', $event)"
                @edit="emit('edit', $event)"
                @connect="emit('connect', $event)"
                @sync="emit('sync', $event)"
                @force-report="emit('forceReport', $event)"
                @delete="emit('delete', $event)" />
        </div>

        <div v-else class="panel flex flex-col items-center px-6 py-16 text-center">
            <svg
                viewBox="0 0 48 48"
                class="h-10 w-10 text-base-content/20"
                fill="none"
                stroke="currentColor"
                stroke-width="1.3"
                aria-hidden="true">
                <rect x="7" y="10" width="34" height="12" rx="2" />
                <rect x="7" y="26" width="34" height="12" rx="2" stroke-dasharray="3 3" />
                <path d="M13 16h.01M13 32h.01" stroke-linecap="round" />
            </svg>
            <p class="mt-3 text-[13px] text-base-content/75">还没有注册任何机器</p>
            <p class="sub mt-1 max-w-sm">注册后会拿到 agent.json，粘贴给 Rose 即可建立长连接。</p>
            <button
                v-if="can('machines:create')"
                class="btn btn-primary btn-sm mt-4 h-7 min-h-7 px-3 text-[11.5px]"
                @click="emit('create')">
                添加第一台机器
            </button>
        </div>
    </main>
</template>
