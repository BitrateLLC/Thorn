<script setup lang="ts">
import MachineFilter from '../../components/machines/MachineFilter.vue'
import NodeTable from '../../components/nodes/NodeTable.vue'
import OverviewBar from '../../components/nodes/OverviewBar.vue'
import type { MachineView, NodeView, OverviewResponse } from '../../shared/api/models'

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
    <main class="mx-auto flex w-full max-w-[1560px] flex-1 flex-col gap-3.5 px-4 pt-3.5 pb-5 lg:px-5">
        <OverviewBar class="rise" :overview="overview" :traffic="traffic" />

        <section class="panel flex flex-col">
            <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-2 px-3.5 pt-3 pb-2.5">
                <div class="flex min-w-0 flex-1 items-center gap-2.5">
                    <span class="micro hidden shrink-0 sm:inline">机器</span>
                    <MachineFilter
                        :machines="machines"
                        :selected-id="selectedMachine?.machine_id ?? null"
                        @select="emit('selectMachine', $event)" />
                </div>

                <div class="flex shrink-0 items-center gap-1.5">
                    <template v-if="selectedMachine">
                        <button
                            class="btn btn-ghost btn-sm h-7 min-h-7 px-2 text-[11.5px] font-normal text-base-content/60"
                            @click="emit('connect', selectedMachine)">
                            接入配置
                        </button>
                        <button
                            class="btn btn-ghost btn-sm h-7 min-h-7 px-2 text-[11.5px] font-normal text-base-content/60"
                            @click="emit('previewDesired', selectedMachine)">
                            下发 JSON
                        </button>
                        <button
                            class="btn btn-sm h-7 min-h-7 border-base-300 bg-transparent px-2 text-[11.5px] font-normal text-base-content/85 hover:border-primary/60 hover:bg-primary/10"
                            :disabled="busyMachineId === selectedMachine.machine_id"
                            @click="emit('sync', selectedMachine)">
                            立即下发
                        </button>
                    </template>
                    <button class="btn btn-primary btn-sm h-7 min-h-7 px-2.5 text-[11.5px]" @click="emit('createNode')">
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

            <div class="border-b border-base-300/70" />

            <div class="px-1.5 pt-1 pb-1.5">
                <NodeTable
                    :nodes="nodes"
                    :show-machine-column="selectedMachine === null"
                    :toggling-node-id="togglingNodeId"
                    @create="emit('createNode')"
                    @edit="emit('editNode', $event)"
                    @toggle="emit('toggleNode', $event)"
                    @delete="emit('deleteNode', $event)" />
            </div>
        </section>
    </main>
</template>
