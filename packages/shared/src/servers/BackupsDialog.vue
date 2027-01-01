<script setup lang="ts">
import { computed } from 'vue'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useI18n } from '@thorn/i18n'
import type { IdcAction, IdcInstanceView, IdcOptions } from '@thorn/api/models'
import ModalShell from '@thorn/ui/ModalShell.vue'
import Segmented from '@thorn/ui/Segmented.vue'
import { formatBytes, formatClock, formatDay } from '../utils/format'
import JobProgress from './JobProgress.vue'
import { canAct, optionsOf } from '../utils/server'

/** 一台云主机的备份：自动备份的间隔，手动创建、恢复、删除 */
const props = defineProps<{
    server: IdcInstanceView | null
    sending: boolean
    act: (server: IdcInstanceView, action: IdcAction) => Promise<boolean>
    cancel: (id: string) => Promise<unknown>
}>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'options', options: IdcOptions): void }>()

const { t } = useI18n()
const { confirm } = useConfirm()

const blocked = computed(() => !props.server || props.sending || !canAct(props.server))
const days = computed({
    get: () => props.server?.backup_days ?? 0,
    set: (backup_days) => props.server && emit('options', { ...optionsOf(props.server), backup_days }),
})
const backups = computed(() => [...(props.server?.backups ?? [])].sort((a, b) => b.created_at - a.created_at))
const when = (secs: number) => `${formatDay(secs)} ${formatClock(secs)}`

/** 数据盘跟不跟着恢复，要说清楚 */
function restoreText(server: IdcInstanceView, data: boolean) {
    if (data) return 'server.backup.restoreBodyAll'
    return server.disks.length ? 'server.backup.restoreBodyDisks' : 'server.backup.restoreBody'
}

async function change(backup: IdcInstanceView['backups'][number], kind: 'restore_backup' | 'delete_backup') {
    const { server } = props
    if (!server) return
    const restore = kind === 'restore_backup'
    const ok = await confirm({
        title: t(restore ? 'server.backup.restoreConfirm' : 'server.backup.deleteConfirm', {
            date: when(backup.created_at),
        }),
        body: restore ? t(restoreText(server, backup.data)) : undefined,
        action: t(restore ? 'server.backup.restore' : 'server.backup.delete'),
        cancel: t('common.cancel'),
        danger: true,
    })
    if (ok) await props.act(server, { kind, id: backup.id })
}
</script>

<template>
    <ModalShell
        :open="server !== null"
        :title="`${t('server.backup')} · ${server?.name ?? ''}`"
        width="max-w-lg"
        body-class="p-5"
        @close="emit('close')">
        <template #head-actions>
            <span v-if="server" class="num text-[13px] text-base-content/55">
                {{ server.backups.length }} / {{ server.backup_limit }}
            </span>
        </template>
        <template v-if="server">
            <div class="mb-4 flex flex-wrap items-center gap-3">
                <span class="text-[13.5px] font-medium">{{ t('server.backup.auto') }}</span>
                <Segmented
                    v-model="days"
                    size="md"
                    :label="t('server.backup.auto')"
                    :options="[
                        { value: 0, label: t('server.backup.off') },
                        { value: 1, label: t('server.backup.daily') },
                        { value: 7, label: t('server.backup.weekly') },
                    ]" />
                <button
                    type="button"
                    class="btn btn-primary btn-sm ml-auto h-9 min-h-9"
                    :disabled="blocked || server.backups.length >= server.backup_limit"
                    @click="act(server, { kind: 'create_backup' })">
                    {{ t('server.job.create_backup') }}
                </button>
            </div>
            <JobProgress class="mb-3" :server="server" :cancel="cancel" />
            <p v-if="backups.length === 0" class="py-8 text-center text-[14px] text-base-content/55">
                {{ t('server.backup.none') }}
            </p>
            <ul v-else class="divide-y divide-base-300/60">
                <li v-for="b in backups" :key="b.id" class="flex items-center gap-1 py-3">
                    <div class="min-w-0 flex-1">
                        <div class="num text-[14px] font-medium">{{ when(b.created_at) }}</div>
                        <div class="num text-[12.5px] text-base-content/50">
                            {{ formatBytes(b.bytes) }}{{ b.data ? ` · ${t('server.backup.withDisks')}` : '' }}
                        </div>
                    </div>
                    <button
                        type="button"
                        class="btn btn-ghost btn-sm h-8 min-h-8"
                        :disabled="blocked || server.rescue"
                        @click="change(b, 'restore_backup')">
                        {{ t('server.backup.restore') }}
                    </button>
                    <button
                        type="button"
                        class="btn btn-ghost btn-sm h-8 min-h-8 text-error"
                        :disabled="blocked"
                        @click="change(b, 'delete_backup')">
                        {{ t('server.backup.delete') }}
                    </button>
                </li>
            </ul>
        </template>
    </ModalShell>
</template>
