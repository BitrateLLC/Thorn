<script setup lang="ts">
import { ref, watch } from 'vue'
import type { IssuedGiftsView } from '@thorn/api/models'
import ModalShell from '@thorn/ui/ModalShell.vue'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useToast } from '@thorn/ui/useToast'
import { giftName, kindName, valueText } from './gift'

/** 刚生成的卡密：服务端只存哈希，关掉就再也看不到了 */
const props = defineProps<{ issued: IssuedGiftsView | null }>()
const emit = defineEmits<{ (e: 'close'): void }>()

const { pushToast } = useToast()
const { confirm } = useConfirm()
const taken = ref(false)
watch(
    () => props.issued,
    () => (taken.value = false),
)

async function copy() {
    try {
        await navigator.clipboard.writeText(props.issued!.codes.join('\n'))
        taken.value = true
        pushToast('success', '已复制')
    } catch {
        pushToast('error', '复制失败，请改用导出')
    }
}

/** 名称是管理员自己写的，可能带逗号，也不能让表格软件当成公式 */
function cell(text: string): string {
    const safe = /^[=+\-@\t\r]/.test(text) ? `'${text}` : text
    return `"${safe.replaceAll('"', '""')}"`
}

function exportCsv() {
    const { gift, codes } = props.issued!
    const until = gift.expires_at ? new Date((gift.expires_at - 1) * 1000).toLocaleDateString('zh-CN') : '长期有效'
    const rest = [kindName(gift.effect.kind), valueText(gift.effect), until, gift.name].map(cell).join(',')
    // 开头的 BOM 让 Excel 按 UTF-8 打开
    const text = `\uFEFF卡密,种类,面值,有效期至,备注名\r\n${codes.map((c) => `${cell(c)},${rest}\r\n`).join('')}`
    const url = URL.createObjectURL(new Blob([text], { type: 'text/csv;charset=utf-8' }))
    const link = document.createElement('a')
    link.href = url
    link.download = `gift-cards-${gift.id}-${new Date().toISOString().slice(0, 10)}.csv`
    link.click()
    setTimeout(() => URL.revokeObjectURL(url), 10_000)
    taken.value = true
}

async function close() {
    const ok =
        taken.value ||
        (await confirm({
            title: '还没有保存卡密',
            body: '关闭后不能再查看这些卡密，只能作废重发。',
            action: '仍然关闭',
            danger: true,
        }))
    if (ok) emit('close')
}
</script>

<template>
    <ModalShell
        :open="issued !== null"
        :title="issued ? `已生成 ${issued.codes.length} 张 · ${giftName(issued.gift)}` : ''"
        width="max-w-md"
        @close="close">
        <template v-if="issued">
            <p class="mb-3 text-[13px] text-warning">卡密只显示这一次，请先导出保存。</p>
            <ul class="num max-h-72 overflow-y-auto text-[13px] leading-7 select-text">
                <li v-for="c in issued.codes" :key="c">{{ c }}</li>
            </ul>
        </template>
        <template #footer>
            <button type="button" class="btn btn-ghost btn-sm h-8 min-h-8" @click="copy">复制全部</button>
            <button type="button" class="btn btn-primary btn-sm h-8 min-h-8" @click="exportCsv">导出 CSV</button>
        </template>
    </ModalShell>
</template>
