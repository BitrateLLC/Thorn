<script setup lang="ts">
import { ref, watch } from 'vue'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useI18n } from '@thorn/i18n'
import type { IdcAction, IdcInstanceView } from '@thorn/api/models'
import { formatClock, formatDay } from '@thorn/shared/utils/format'
import { busyText } from '@thorn/shared/utils/server'
import ModalShell from '@thorn/ui/ModalShell.vue'

/** 一台云主机的快照：创建、恢复、删除 */
const props = defineProps<{
    server: IdcInstanceView | null
    sending: boolean
    act: (server: IdcInstanceView, action: IdcAction) => Promise<boolean>
}>()
const emit = defineEmits<{ (e: 'close'): void }>()

const { t } = useI18n()
const { confirm } = useConfirm()
const name = ref('')

function suggest() {
    const now = new Date()
    const two = (n: number) => String(n).padStart(2, '0')
    name.value = `snap-${two(now.getMonth() + 1)}${two(now.getDate())}-${two(now.getHours())}${two(now.getMinutes())}`
}
watch(() => props.server?.id, suggest)

async function create() {
    if (props.server && (await props.act(props.server, { kind: 'create_snapshot', name: name.value.trim() }))) suggest()
}

async function change(snapshot: string, kind: 'rollback_snapshot' | 'delete_snapshot') {
    const { server } = props
    if (!server) return
    const restore = kind === 'rollback_snapshot'
    const ok = await confirm({
        title: t(restore ? 'portal.server.restoreConfirm' : 'portal.server.deleteConfirm', { name: snapshot }),
        body: restore ? t(server.disks.length ? 'portal.server.restoreBodyDisks' : 'portal.server.restoreBody') : undefined,
        action: t(restore ? 'portal.server.restore' : 'portal.server.delete'),
        cancel: t('common.cancel'),
        danger: true,
    })
    if (ok) await props.act(server, { kind, name: snapshot })
}
</script>

<template>
    <ModalShell
        :open="server !== null"
        :title="`${t('portal.server.snapshots')} · ${server?.name ?? ''}`"
        width="max-w-lg"
        body-class="p-5"
        @close="emit('close')">
        <template #head-actions>
            <span v-if="server" class="num text-[13px] text-base-content/55">
                {{ server.snapshots.length }} / {{ server.snapshot_limit }}
            </span>
        </template>
        <template v-if="server">
            <form
                v-if="server.snapshots.length < server.snapshot_limit"
                class="mb-4 flex gap-2"
                @submit.prevent="create">
                <input
                    v-model="name"
                    class="input num h-10 min-w-0 flex-1 text-[14px]"
                    :aria-label="t('portal.server.name')"
                    pattern="[A-Za-z][A-Za-z0-9_\-]+"
                    minlength="2"
                    maxlength="40"
                    required />
                <button
                    type="submit"
                    class="portal-btn-primary !h-10 shrink-0"
                    :disabled="sending || Boolean(busyText(server))">
                    {{ t('portal.server.snapshotNew') }}
                </button>
            </form>
            <p v-if="busyText(server)" class="mb-3 flex items-center gap-2 text-[13.5px] text-warning">
                <span class="loading loading-spinner loading-xs" />
                {{ busyText(server) }}
            </p>
            <p v-if="server.snapshots.length === 0" class="py-8 text-center text-[14px] text-base-content/55">
                {{ t('portal.server.snapshotNone') }}
            </p>
            <ul v-else class="divide-y divide-base-300/60">
                <li v-for="s in server.snapshots" :key="s.name" class="flex items-center gap-2 py-3">
                    <div class="min-w-0 flex-1">
                        <div class="num truncate text-[14px] font-medium">{{ s.name }}</div>
                        <div class="num text-[12.5px] text-base-content/50">
                            {{ formatDay(s.created_at) }} {{ formatClock(s.created_at) }}
                        </div>
                    </div>
                    <button
                        type="button"
                        class="portal-btn-ghost"
                        :disabled="sending || Boolean(busyText(server))"
                        @click="change(s.name, 'rollback_snapshot')">
                        {{ t('portal.server.restore') }}
                    </button>
                    <button
                        type="button"
                        class="portal-btn-ghost !text-error hover:!bg-error/10"
                        :disabled="sending || Boolean(busyText(server))"
                        @click="change(s.name, 'delete_snapshot')">
                        {{ t('portal.server.delete') }}
                    </button>
                </li>
            </ul>
        </template>
    </ModalShell>
</template>
