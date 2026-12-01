<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import ModuleHeader from '../components/layout/ModuleHeader.vue'
import AgentConnectModal from '../components/machines/AgentConnectModal.vue'
import MachineDetailModal from '../components/machines/MachineDetailModal.vue'
import MachineModal from '../components/machines/MachineModal.vue'
import DesiredStateModal from '../components/nodes/DesiredStateModal.vue'
import NodeEditorModal from '../components/nodes/NodeEditorModal.vue'
import { useAuth } from '../composables/useAuth'
import { usePanelStore } from '../composables/usePanelStore'
import { useToast } from '../composables/useToast'
import { findModule } from '../shared/constants/modules'
import LogsPage from './nodes/LogsPage.vue'
import MachinesPage from './nodes/MachinesPage.vue'
import NodesPage from './nodes/NodesPage.vue'
import type { CreateNodeReq, MachineView, NodeView, SyncLogView, UpdateNodeReq } from '../shared/api/models'

const store = usePanelStore()
const { hasPermission } = useAuth()
const { pushToast } = useToast()

// 子页面由 vue-router 决定：机器管理 / 节点管理 / 下发日志
const route = useRoute()
const router = useRouter()
const children = computed(() =>
    (findModule('nodes')?.children ?? []).filter((c) => !c.permission || hasPermission(c.permission)),
)
const childId = computed(() => route.meta.child || 'machines')

function navigateChild(path: string) {
    void router.push(path)
}

const machineModalOpen = ref(false)
const editingMachine = ref<MachineView | null>(null)

const connectModalOpen = ref(false)
const connectMachineId = ref<string | null>(null)

const nodeModalOpen = ref(false)
const editingNode = ref<NodeView | null>(null)

const desiredModalOpen = ref(false)
const desiredPayload = ref<Record<string, unknown> | null>(null)
const loadingDesired = ref(false)

// 机器详情：双击卡片或点详情图标打开
const detailOpen = ref(false)
const detailMachineId = ref<string | null>(null)
const detailLogs = ref<SyncLogView[]>([])
let detailReqSeq = 0
let desiredReqSeq = 0

const connectMachine = computed(() => store.machines.value.find((m) => m.machine_id === connectMachineId.value) ?? null)

const detailMachine = computed(() => store.machines.value.find((m) => m.machine_id === detailMachineId.value) ?? null)

const detailNodes = computed(() => store.nodes.value.filter((n) => n.machine_id === detailMachineId.value))

const detailTraffic = computed(() =>
    detailMachineId.value ? (store.traffic.value[detailMachineId.value] ?? null) : null,
)

function openCreateMachine() {
    editingMachine.value = null
    machineModalOpen.value = true
}

function openEditMachine(m: MachineView) {
    editingMachine.value = m
    machineModalOpen.value = true
}

async function openMachineDetail(m: MachineView) {
    const seq = ++detailReqSeq
    store.selectMachine(m.machine_id)
    detailMachineId.value = m.machine_id
    detailOpen.value = true
    detailLogs.value = []
    const fetched = await store.fetchMachineLogs(m.machine_id, 40)
    if (seq !== detailReqSeq || !detailOpen.value || detailMachineId.value !== m.machine_id) return
    detailLogs.value = fetched
}

function editFromDetail(m: MachineView) {
    detailOpen.value = false
    openEditMachine(m)
}

function connectFromDetail(m: MachineView) {
    detailOpen.value = false
    openConnectModal(m)
}

function deleteFromDetail(m: MachineView) {
    detailOpen.value = false
    void store.deleteMachine(m)
}

function openConnectModal(m: MachineView) {
    connectMachineId.value = m.machine_id
    connectModalOpen.value = true
}

async function handleSaveMachine(payload: {
    machine_id: string
    name: string
    token?: string
    remark: string
    region?: string | null
    traffic_limit_bytes?: number | null
    expires_at?: number | null
}) {
    const wasCreating = editingMachine.value === null
    const result = await store.saveMachine(editingMachine.value, payload)
    if (!result) return
    machineModalOpen.value = false
    if (wasCreating) {
        connectMachineId.value = result.machine_id
        connectModalOpen.value = true
    }
}

async function openDesiredPreview(m: MachineView) {
    const seq = ++desiredReqSeq
    desiredModalOpen.value = true
    loadingDesired.value = true
    desiredPayload.value = null
    const data = await store.fetchDesiredState(m.machine_id)
    if (seq !== desiredReqSeq || !desiredModalOpen.value) return
    loadingDesired.value = false
    if (data) {
        desiredPayload.value = data
    } else {
        desiredModalOpen.value = false
    }
}

function openCreateNode() {
    if (store.machines.value.length === 0) {
        pushToast('warning', '请先添加一台 Rose Agent 机器，再创建节点')
        openCreateMachine()
        return
    }
    editingNode.value = null
    nodeModalOpen.value = true
}

function openEditNode(node: NodeView) {
    editingNode.value = node
    nodeModalOpen.value = true
}

async function handleCreateNode(payload: CreateNodeReq) {
    if (await store.createNode(payload)) {
        nodeModalOpen.value = false
    }
}

async function handleUpdateNode(id: number, payload: UpdateNodeReq) {
    if (await store.updateNode(id, payload)) {
        nodeModalOpen.value = false
    }
}
</script>

<template>
    <div class="flex min-h-full flex-col">
        <ModuleHeader title="代理节点">
            <template #badge>
                <span class="num text-[11px] text-base-content/70">
                    {{ store.machines.value.length }} 台机器 · {{ store.overview.value?.nodes_total ?? 0 }} 个节点
                </span>
            </template>

            <template #actions>
                <label class="flex cursor-pointer select-none items-center gap-2">
                    <input
                        type="checkbox"
                        class="peer sr-only"
                        :checked="store.autoRefresh.value"
                        @change="store.autoRefresh.value = ($event.target as HTMLInputElement).checked" />
                    <span
                        class="relative h-[18px] w-8 rounded-full bg-base-content/20 shadow-inner transition-colors duration-200 peer-checked:bg-primary peer-focus-visible:ring-2 peer-focus-visible:ring-primary/60 peer-focus-visible:ring-offset-2 peer-focus-visible:ring-offset-base-200">
                        <span
                            class="absolute top-[2px] left-[2px] h-[14px] w-[14px] rounded-full bg-base-content/80 shadow-sm transition-all duration-200 peer-checked:translate-x-[14px] peer-checked:bg-white" />
                    </span>
                    <span class="micro">Auto 3s</span>
                </label>

                <button
                    class="flex h-7 items-center gap-1.5 rounded-md px-2 text-[11px] text-base-content/70 transition-colors hover:bg-base-300/60 hover:text-base-content disabled:opacity-40"
                    :disabled="store.refreshing.value"
                    title="立即刷新数据"
                    aria-label="立即刷新数据"
                    @click="store.refreshAll()">
                    <svg
                        viewBox="0 0 24 24"
                        class="h-4 w-4"
                        :class="{ 'animate-spin': store.refreshing.value }"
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

        <!-- 窄屏没有侧栏下拉，子页面在这里切换 -->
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
                    @click="navigateChild(c.path)">
                    {{ c.label }}
                </button>
            </div>
        </div>

        <MachinesPage
            v-if="childId === 'machines'"
            :machines="store.machines.value"
            :traffic="store.traffic.value"
            :overview="store.overview.value"
            :selected-machine-id="store.selectedMachineId.value"
            :busy-machine-id="store.busyMachineId.value"
            @create="openCreateMachine"
            @select="store.selectMachine($event.machine_id)"
            @open="openMachineDetail"
            @edit="openEditMachine"
            @connect="openConnectModal"
            @sync="store.syncMachine"
            @force-report="store.forceReportMachine"
            @delete="store.deleteMachine" />

        <NodesPage
            v-else-if="childId === 'nodes'"
            :machines="store.machines.value"
            :nodes="store.nodes.value"
            :overview="store.overview.value"
            :traffic="store.traffic.value"
            :selected-machine="store.selectedMachine.value"
            :busy-machine-id="store.busyMachineId.value"
            :toggling-node-id="store.togglingNodeId.value"
            @select-machine="store.selectMachine"
            @connect="openConnectModal"
            @preview-desired="openDesiredPreview"
            @sync="store.syncMachine"
            @create-node="openCreateNode"
            @edit-node="openEditNode"
            @toggle-node="store.toggleNode"
            @delete-node="store.deleteNode" />

        <LogsPage
            v-else
            :machines="store.machines.value"
            :logs="store.logs.value"
            :selected-machine="store.selectedMachine.value"
            @select-machine="store.selectMachine" />

        <MachineModal
            :open="machineModalOpen"
            :editing="editingMachine"
            :saving="store.savingMachine.value"
            @close="machineModalOpen = false"
            @save="handleSaveMachine" />

        <MachineDetailModal
            :open="detailOpen"
            :machine="detailMachine"
            :nodes="detailNodes"
            :logs="detailLogs"
            :traffic="detailTraffic"
            @close="detailOpen = false"
            @sync="store.syncMachine"
            @connect="connectFromDetail"
            @force-report="store.forceReportMachine"
            @edit="editFromDetail"
            @delete="deleteFromDetail" />

        <AgentConnectModal
            :open="connectModalOpen"
            :machine="connectMachine"
            @close="connectModalOpen = false"
            @rotate-token="store.rotateMachineToken" />

        <NodeEditorModal
            :open="nodeModalOpen"
            :editing="editingNode"
            :machines="store.machines.value"
            :default-machine-id="store.selectedMachineId.value"
            :saving="store.savingNode.value"
            @close="nodeModalOpen = false"
            @create="handleCreateNode"
            @update="handleUpdateNode" />

        <DesiredStateModal
            :open="desiredModalOpen"
            :machine-id="store.selectedMachine.value?.machine_id ?? ''"
            :payload="desiredPayload"
            :loading="loadingDesired"
            @close="desiredModalOpen = false" />
    </div>
</template>
