<script setup lang="ts">
import MachineFilter from '../../components/machines/MachineFilter.vue'
import NodeTable from '../../components/nodes/NodeTable.vue'
import OverviewBar from '../../components/nodes/OverviewBar.vue'
import type { MachineView, NodeView, OverviewResponse } from '../../shared/api/models'
import { useAuth } from '../../composables/useAuth'

/** 按钮级权限 */
const { hasPermission: can } = useAuth()

defineProps<{
    machines: MachineView[]
    nodes: NodeView[]
    overview: OverviewResponse | null
    traffic: Record<string, { upBps: number; downBps: number }>
    selectedMachine: MachineView | null
    busyMachineId: string | null
    togglingNodeId: number | null
}>()

const emit = defineEmits<{
    (e: 'selectMachine', machineId: string | null): void
    (e: 'connect', machine: MachineView): void
    (e: 'previewDesired', machine: MachineView): void
    (e: 'sync', machine: MachineView): void
    (e: 'createNode'): void
    (e: 'editNode', node: NodeView): void
    (e: 'toggleNode', node: NodeView): void
    (e: 'deleteNode', node: NodeView): void
}>()
</script>

<template>
    <main class="page-shell flex flex-1 flex-col gap-3.5 pt-4 pb-5">
        <OverviewBar class="rise" :overview="overview" :traffic="traffic" />

        <section class="panel overflow-hidden">
            <div class="flex flex-wrap items-center justify-between gap-3 border-b border-base-300 px-4 py-3">
                <MachineFilter
                    :machines="machines"
                    :selected-id="selectedMachine?.machine_id ?? null"
                    @select="emit('selectMachine', $event)" />

                <div class="flex flex-wrap items-center gap-1.5">
                    <template v-if="selectedMachine">
                        <button
                            class="btn btn-ghost btn-sm h-9 min-h-9 px-3 text-[13.5px] font-normal text-base-content/60"
                            @click="emit('connect', selectedMachine)">
                            接入配置
                        </button>
                        <button
                            class="btn btn-ghost btn-sm h-9 min-h-9 px-3 text-[13.5px] font-normal text-base-content/60"
                            @click="emit('previewDesired', selectedMachine)">
                            下发 JSON
                        </button>
                        <button
                            v-if="can('machines:update')"
                            class="btn btn-sm h-9 min-h-9 border-base-300 bg-transparent px-3 text-[13.5px] font-normal text-base-content/85 hover:border-primary/60 hover:bg-primary/10"
                            :disabled="busyMachineId === selectedMachine.machine_id"
                            @click="emit('sync', selectedMachine)">
                            立即下发
                        </button>
                    </template>
                    <button
                        v-if="can('nodes:create')"
                        class="btn btn-primary btn-sm h-9 min-h-9 px-3.5 text-[13.5px]"
                        @click="emit('createNode')">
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
                        新增节点
                    </button>
                </div>
            </div>

            <NodeTable
                :nodes="nodes"
                :show-machine-column="selectedMachine === null"
                :toggling-node-id="togglingNodeId"
                @create="emit('createNode')"
                @edit="emit('editNode', $event)"
                @toggle="emit('toggleNode', $event)"
                @delete="emit('deleteNode', $event)" />
        </section>
    </main>
</template>
