<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type { IdcClusterView } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import { useAuth } from '@thorn/shared/useAuth'
import { useConfirm } from '@thorn/ui/useConfirm'
import FormField from '@thorn/ui/FormField.vue'
import ModalShell from '@thorn/ui/ModalShell.vue'
import Select from '@thorn/ui/Select.vue'
import ChoreList from './ChoreList.vue'
import { useChores } from './useChores'

/** 集群里的虚拟机模板：让 Orris 下载官方镜像做一个，或者删掉它做的 */
const props = defineProps<{
    cluster: IdcClusterView | null
    busy: boolean
    run: (action: () => Promise<unknown>, done: string) => Promise<boolean>
}>()
const emit = defineEmits<{ (e: 'close'): void }>()

const { hasPermission: can } = useAuth()
const { confirm } = useConfirm()
const chores = useChores(() => props.cluster)

const NAMES: Record<string, string> = {
    debian: 'Debian',
    ubuntu: 'Ubuntu',
    almalinux: 'AlmaLinux',
    rocky: 'Rocky Linux',
}
/** debian-12 → Debian 12 */
const systemName = (id: string) => id.replace(/^([a-z]+)-/, (_, name: string) => `${NAMES[name] ?? name} `)
const capable = computed(() => props.cluster?.features.includes('templates') ?? false)
const templates = computed(() =>
    [...(props.cluster?.inventory.templates ?? [])].sort((a, b) => a.name.localeCompare(b.name) || a.vmid - b.vmid),
)
/** 只能做在 Orris 所在的节点上 */
const storages = computed(() => {
    const { storages = [], home = null } = props.cluster?.inventory ?? {}
    return [...new Set(storages.filter((s) => s.shared || !home || s.node === home).map((s) => s.name))].sort()
})
const system = ref<string>()
const storage = ref<string>()
watch(
    () => props.cluster?.id,
    (id) => {
        if (!id) return
        system.value = props.cluster?.inventory.systems?.[0]
        storage.value = storages.value[0]
    },
    { immediate: true },
)

const build = () =>
    props.run(
        () => idcApi.buildTemplate(props.cluster!.id, system.value!, storage.value!),
        '已开始制作，一般要几分钟',
    )
async function remove(t: IdcClusterView['inventory']['templates'][number]) {
    const ok = await confirm({
        title: `删除模板「${t.name}」？`,
        body: '已经开通的云主机不受影响。没有其他同名模板的话，用它的镜像就开不出新机、也不能重装了。',
        details: [{ label: '位置', value: `${t.node} · VMID ${t.vmid}` }],
        action: '删除',
        danger: true,
    })
    if (ok) await props.run(() => idcApi.deleteTemplate(props.cluster!.id, t.vmid), '已开始删除')
}
</script>

<template>
    <ModalShell
        :open="cluster !== null"
        :title="`「${cluster?.name ?? ''}」的模板`"
        width="max-w-2xl"
        body-class="flex flex-col gap-5 p-5"
        @close="emit('close')">
        <template v-if="cluster">
            <p v-if="templates.length === 0" class="py-4 text-center text-[13px] text-base-content/50">还没有模板</p>
            <ul v-else class="divide-y divide-base-300/50 text-[13px]">
                <li v-for="t in templates" :key="`${t.node}/${t.vmid}`" class="flex min-h-12 items-center gap-3">
                    <div class="min-w-0 flex-1">
                        <span class="num font-medium">{{ t.name }}</span>
                        <div class="num truncate text-[12px] text-base-content/50">
                            {{ [t.node, `VMID ${t.vmid}`, t.storage, `${t.disk_gb} GB`].filter(Boolean).join(' · ') }}
                        </div>
                    </div>
                    <span v-if="!t.ours" class="text-[12px] text-base-content/50">手动创建</span>
                    <button
                        v-else-if="can('idc:delete')"
                        type="button"
                        class="act !text-error"
                        :disabled="busy"
                        @click="remove(t)">
                        删除
                    </button>
                </li>
            </ul>

            <form v-if="can('idc:update')" class="border-t border-base-300/60 pt-4" @submit.prevent="build">
                <template v-if="capable">
                    <div class="flex flex-wrap items-end gap-2.5">
                        <FormField label="系统" class="min-w-40 flex-1">
                            <Select
                                v-model="system"
                                class="w-full"
                                :options="
                                    (cluster.inventory.systems ?? []).map((s) => ({ value: s, label: systemName(s) }))
                                " />
                        </FormField>
                        <FormField label="存储" class="min-w-40 flex-1">
                            <Select
                                v-model="storage"
                                class="w-full"
                                placeholder="没有可用的存储"
                                :options="storages.map((s) => ({ value: s, label: s }))" />
                        </FormField>
                        <button
                            type="submit"
                            class="btn btn-primary btn-sm h-8 min-h-8"
                            :disabled="busy || !system || !storage || !cluster.online">
                            制作模板
                        </button>
                    </div>
                    <p class="mt-2.5 text-[12px] leading-relaxed text-base-content/50">
                        从发行版官网下载云镜像，装好 QEMU Guest Agent。做在 Orris 所在的节点{{
                            cluster.inventory.home ? `（${cluster.inventory.home}）` : ''
                        }}上，完成后自动加一个同名的镜像。
                    </p>
                </template>
                <p v-else class="text-[12.5px] text-base-content/60">
                    要在这里制作模板，Orris 得是新版本，并且装在 amd64 的节点上。
                </p>
            </form>
            <ChoreList :chores="chores.filter((c) => c.kind.endsWith('_template'))" />
        </template>
    </ModalShell>
</template>
