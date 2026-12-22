<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useToast } from '../../composables/useToast'
import type { MachineView, UpgradeOverview } from '../../shared/api/models'
import { canUpgrade, isUpgrading, upgradeStatus } from '../../shared/utils/upgrade'
import ModalShell from '../layout/ModalShell.vue'

const props = defineProps<{
    open: boolean
    machines: MachineView[]
    upgrades: UpgradeOverview | null
    checking: boolean
    starting: boolean
}>()

const emit = defineEmits<{
    (e: 'close'): void
    (e: 'check'): void
    (e: 'start', machineIds: string[]): void
}>()

const { pushToast } = useToast()

/** 旧版 Agent 不认识升级指令：第一遍装上新版本，第二遍由新版本开启面板升级 */
const MANUAL_COMMAND = 'sudo rose upgrade && sudo rose upgrade'

const rows = computed(() => {
    const byId = new Map(props.upgrades?.machines.map((u) => [u.machine_id, u]))
    return props.machines.map((m) => {
        const u = byId.get(m.machine_id)
        return {
            machine: m,
            status: upgradeStatus(m, u),
            eligible: canUpgrade(m, u),
            upgrading: isUpgrading(u),
            manual: m.online && !!u && u.outdated && !u.supported,
        }
    })
})

// 记录取消勾选的机器，这样默认全选，新出现的可升级机器也会选上
const unchecked = ref(new Set<string>())
watch(
    () => props.open,
    () => {
        unchecked.value = new Set()
    },
)

const eligible = computed(() => rows.value.filter((r) => r.eligible).map((r) => r.machine.machine_id))
const chosen = computed(() => eligible.value.filter((id) => !unchecked.value.has(id)))

function toggle(id: string) {
    const next = new Set(unchecked.value)
    if (!next.delete(id)) next.add(id)
    unchecked.value = next
}

function toggleAll() {
    unchecked.value = chosen.value.length === eligible.value.length ? new Set(eligible.value) : new Set()
}

const subtitle = computed(() => {
    const u = props.upgrades
    if (u?.check_error) return `检查失败：${u.check_error}`
    return u?.latest ? `最新版本 ${u.latest}` : '正在获取最新版本'
})

async function copyCommand() {
    try {
        await navigator.clipboard.writeText(MANUAL_COMMAND)
        pushToast('success', '已复制升级命令，请在机器上执行')
    } catch {
        pushToast('error', `复制失败，请手动执行：${MANUAL_COMMAND}`)
    }
}
</script>

<template>
    <ModalShell
        :open="open"
        title="升级 Rose"
        :subtitle="subtitle"
        width="max-w-xl"
        body-class="px-4 py-1"
        @close="emit('close')">
        <template #head-actions>
            <button
                class="btn btn-ghost btn-sm h-8 min-h-8 px-2.5 text-[13px] font-normal text-base-content/70"
                :disabled="checking"
                @click="emit('check')">
                {{ checking ? '检查中' : '检查更新' }}
            </button>
        </template>

        <ul class="divide-y divide-base-300/60">
            <li v-for="r in rows" :key="r.machine.machine_id" class="py-2.5">
                <label class="flex items-center gap-3" :class="r.eligible ? 'cursor-pointer' : 'cursor-default'">
                    <input
                        type="checkbox"
                        class="checkbox checkbox-xs checkbox-primary"
                        :checked="r.eligible && !unchecked.has(r.machine.machine_id)"
                        :disabled="!r.eligible"
                        @change="toggle(r.machine.machine_id)" />
                    <span class="min-w-0 flex-1 truncate text-[14px]" :title="r.machine.name">{{ r.machine.name }}</span>
                    <span class="num shrink-0 text-[13px] text-base-content/60">
                        {{ r.machine.agent_version ? `v${r.machine.agent_version}` : '—' }}
                    </span>
                    <span class="flex w-28 shrink-0 items-center justify-end gap-1.5 text-[13px]" :class="r.status.tone">
                        <span v-if="r.upgrading" class="loading loading-spinner loading-xs" />
                        <button
                            v-if="r.manual"
                            type="button"
                            class="text-warning underline-offset-2 hover:underline"
                            title="复制升级命令"
                            @click.prevent="copyCommand">
                            复制命令
                        </button>
                        <span v-else class="truncate" :title="r.status.text">{{ r.status.text }}</span>
                    </span>
                </label>
                <p v-if="r.status.error" class="num mt-1 pl-7 text-[12.5px] break-all text-error/90">
                    {{ r.status.error }}
                </p>
            </li>
        </ul>

        <template #footer>
            <button
                v-if="eligible.length > 1"
                class="btn btn-ghost btn-sm mr-auto h-8 min-h-8 px-2.5 text-[13px] font-normal text-base-content/70"
                @click="toggleAll">
                {{ chosen.length === eligible.length ? '取消全选' : '全选' }}
            </button>
            <button class="btn btn-ghost btn-sm h-8 min-h-8 px-3 text-[13px] font-normal" @click="emit('close')">
                关闭
            </button>
            <button
                class="btn btn-primary btn-sm h-8 min-h-8 px-3.5 text-[13px]"
                :disabled="chosen.length === 0 || starting"
                @click="emit('start', chosen)">
                升级{{ chosen.length > 0 ? ` ${chosen.length} 台` : '' }}
            </button>
        </template>
    </ModalShell>
</template>
