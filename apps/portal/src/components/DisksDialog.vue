<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import type { IdcInstanceDisk, IdcInstanceView, PaymentProviderInfo } from '@thorn/api/models'
import { myIdcApi } from '@thorn/api/idc'
import { formatPrice } from '@thorn/shared/utils/price'
import { busyText, diskState, diskText } from '@thorn/shared/utils/server'
import { useConfirm } from '@thorn/ui/useConfirm'
import ModalShell from '@thorn/ui/ModalShell.vue'
import DiskCheckout from './DiskCheckout.vue'

/** 一台云主机的数据盘：加购、扩容、删除 */
const props = defineProps<{
    server: IdcInstanceView | null
    providers: PaymentProviderInfo[]
    sending: boolean
    change: (save: () => Promise<unknown>) => Promise<boolean>
}>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'ordered', paid: boolean): void }>()

const { t } = useI18n()
const { confirm } = useConfirm()
/** 正在买的：new 为新的一块，否则是要扩容的那块的编号 */
const buying = ref('')
watch(
    () => props.server?.id,
    () => (buying.value = ''),
)

/** 永久的云主机没有剩余时间可算，不能自己加购 */
const offer = computed(() => (props.server?.expires_at ? props.server.disk_offer : null))
const locked = computed(() => props.sending || Boolean(props.server && busyText(props.server)))
const canAdd = computed(() => offer.value && props.server!.disks.length < offer.value.max_disks)
const canGrow = (d: IdcInstanceDisk) => offer.value && d.gb + offer.value.step_gb <= offer.value.max_gb

async function remove(disk: IdcInstanceDisk) {
    const { server } = props
    if (!server) return
    const ok = await confirm({
        title: t('portal.disk.deleteConfirm', { size: diskText(disk.gb) }),
        body: t('portal.disk.deleteBody'),
        details: [
            { label: t('portal.server.name'), value: server.name },
            { label: t('server.disk.id'), value: disk.id },
        ],
        action: t('portal.server.delete'),
        cancel: t('common.cancel'),
        danger: true,
    })
    if (ok) await props.change(() => myIdcApi.deleteDisk(server.id, disk.id))
}
</script>

<template>
    <ModalShell
        :open="server !== null && !buying"
        :title="`${t('server.disk')} · ${server?.name ?? ''}`"
        width="max-w-lg"
        body-class="p-5"
        @close="emit('close')">
        <template v-if="server">
            <p v-if="busyText(server)" class="mb-3 flex items-center gap-2 text-[13.5px] text-warning">
                <span class="loading loading-spinner loading-xs" />
                {{ busyText(server) }}
            </p>
            <p v-if="server.disks.length === 0" class="py-8 text-center text-[14px] text-base-content/55">
                {{ t('server.disk.none') }}
            </p>
            <ul v-else class="divide-y divide-base-300/60">
                <li v-for="d in server.disks" :key="d.id" class="flex items-center gap-2 py-3">
                    <div class="min-w-0 flex-1">
                        <div class="num text-[14px] font-medium">
                            {{ diskText(d.gb) }}
                            <span v-if="diskState(d)" class="ml-1.5 text-[12.5px] font-normal text-warning">
                                {{ diskState(d) }}
                            </span>
                        </div>
                        <div class="num truncate text-[12.5px] text-base-content/50">
                            {{ formatPrice(d.price_cents, server.currency) }} / {{ t('portal.term.month') }} · {{ d.id }}
                        </div>
                    </div>
                    <template v-if="!d.deleting">
                        <button
                            v-if="canGrow(d) && !d.lost"
                            type="button"
                            class="portal-btn-ghost"
                            :disabled="locked"
                            @click="buying = d.id">
                            {{ t('portal.disk.grow') }}
                        </button>
                        <button
                            type="button"
                            class="portal-btn-ghost !text-error hover:!bg-error/10"
                            :disabled="locked"
                            @click="remove(d)">
                            {{ t('portal.server.delete') }}
                        </button>
                    </template>
                </li>
            </ul>
            <p class="mt-3 text-[12.5px] leading-relaxed text-base-content/55">
                {{ t(server.disk_offer?.in_backups ? 'server.disk.hintAll' : 'server.disk.hint') }}
            </p>
            <button
                v-if="canAdd"
                type="button"
                class="portal-btn-primary mt-4 w-full"
                :disabled="locked"
                @click="buying = 'new'">
                {{ t('portal.disk.add') }}
            </button>
        </template>
    </ModalShell>
    <DiskCheckout
        :server="buying ? server : null"
        :disk="server?.disks.find((d) => d.id === buying) ?? null"
        :providers="providers"
        @close="buying = ''"
        @ordered="emit('ordered', $event)" />
</template>
