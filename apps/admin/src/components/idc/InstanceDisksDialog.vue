<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useConfirm } from '@thorn/ui/useConfirm'
import type { IdcAdminInstanceView, IdcInstanceDisk } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import { formatPrice } from '@thorn/shared/utils/price'
import { busyText, diskState, diskText } from '@thorn/shared/utils/server'
import { useI18n } from '@thorn/i18n'
import FormField from '@thorn/ui/FormField.vue'
import ModalShell from '@thorn/ui/ModalShell.vue'
import NumberInput from '@thorn/ui/NumberInput.vue'

/** 一台云主机的数据盘：直接添加、扩容、改价、删除，不产生订单 */
const props = defineProps<{
    server: IdcAdminInstanceView | null
    busy: boolean
    run: (action: () => Promise<unknown>, done: string) => Promise<boolean>
}>()
const emit = defineEmits<{ (e: 'close'): void }>()

const { t } = useI18n()
const { confirm } = useConfirm()
/** 正在改的那块；null 时是添加新的 */
const changing = ref<IdcInstanceDisk | null>(null)
const gb = ref<number | null>(null)
const price = ref<number | null>(null)
const locked = computed(() => props.busy || Boolean(props.server && busyText(props.server)))

function pick(disk: IdcInstanceDisk | null) {
    const offer = props.server?.disk_offer
    changing.value = disk
    gb.value = disk?.gb ?? offer?.step_gb ?? 10
    price.value = (disk?.price_cents ?? offer?.price_cents ?? 0) / 100
}
watch(
    () => props.server?.id,
    () => pick(null),
)

async function submit() {
    const { server } = props
    if (!server || gb.value === null) return
    const req = { disk: changing.value?.id, gb: gb.value, price_cents: Math.round((price.value ?? 0) * 100) }
    if (await props.run(() => idcApi.setDisk(server.id, req), '已保存，正在应用')) pick(null)
}

async function remove(disk: IdcInstanceDisk) {
    const { server } = props
    if (!server) return
    const ok = await confirm({
        title: `删除 ${diskText(disk.gb)} 的数据盘？`,
        body: '盘上的数据会一起删除，无法恢复。已付的费用不会自动退。',
        details: [
            { label: '云主机', value: server.name },
            { label: '用户', value: server.username },
            { label: '编号', value: disk.id },
        ],
        action: '删除',
        danger: true,
    })
    if (ok && (await props.run(() => idcApi.deleteDisk(server.id, disk.id), '已提交删除'))) pick(null)
}
</script>

<template>
    <ModalShell
        :open="server !== null"
        :title="`「${server?.name ?? ''}」的数据盘`"
        width="max-w-lg"
        body-class="p-5"
        @close="emit('close')">
        <template v-if="server">
            <p v-if="server.disks.length === 0" class="pb-5 text-center text-[13px] text-base-content/50">还没有数据盘</p>
            <ul v-else class="mb-4 divide-y divide-base-300/50 text-[13px]">
                <li v-for="d in server.disks" :key="d.id" class="flex min-h-12 items-center gap-3">
                    <div class="min-w-0 flex-1">
                        <span class="num font-medium">{{ diskText(d.gb) }}</span>
                        <span v-if="diskState(d)" class="ml-2 text-[12px] text-warning">{{ diskState(d) }}</span>
                        <div class="num truncate text-[12px] text-base-content/50">
                            {{ formatPrice(d.price_cents, server.currency) }} / 月 · {{ d.id }}
                        </div>
                    </div>
                    <template v-if="!d.deleting">
                        <button v-if="!d.lost" type="button" class="act !text-primary" :disabled="locked" @click="pick(d)">
                            修改
                        </button>
                        <button type="button" class="act !text-error" :disabled="locked" @click="remove(d)">删除</button>
                    </template>
                </li>
            </ul>
            <form class="border-t border-base-300/60 pt-4" @submit.prevent="submit">
                <div class="mb-2 flex items-center justify-between text-[12.5px] font-medium">
                    {{ changing ? `修改 ${changing.id}` : '添加数据盘' }}
                    <button v-if="changing" type="button" class="act" @click="pick(null)">取消</button>
                </div>
                <div class="flex items-end gap-2">
                    <FormField label="大小" for="disk-gb" class="flex-1">
                        <NumberInput id="disk-gb" v-model="gb" :min="changing?.gb ?? 1" unit="GB" />
                    </FormField>
                    <FormField label="每月价格" for="disk-price" class="flex-1">
                        <NumberInput id="disk-price" v-model="price" :step="0.01" :unit="server.currency" />
                    </FormField>
                    <button type="submit" class="btn btn-primary btn-sm h-8 min-h-8" :disabled="locked">
                        {{ changing ? '保存' : '添加' }}
                    </button>
                </div>
                <p class="mt-2.5 text-[12px] leading-relaxed text-base-content/50">
                    {{ busyText(server) || t(server.disk_offer?.in_backups ? 'server.disk.hintAll' : 'server.disk.hint') }}
                </p>
            </form>
        </template>
    </ModalShell>
</template>
