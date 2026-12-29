<script setup lang="ts">
import { ref, watch } from 'vue'
import { useToast } from '@thorn/ui/useToast'
import type { IdcPoolView } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import FormField from '@thorn/ui/FormField.vue'
import ModalShell from '@thorn/ui/ModalShell.vue'

/** 共享公网 IP 的端口转发，要在 PVE 主机上运行 */
const props = defineProps<{ pool: IdcPoolView | null }>()
const emit = defineEmits<{ (e: 'close'): void }>()

const { pushToast } = useToast()
const script = ref('')

watch(
    () => props.pool?.id,
    async (id) => {
        script.value = ''
        if (!id) return
        try {
            const text = await idcApi.natScript(id)
            if (props.pool?.id === id) script.value = text
        } catch (err) {
            pushToast('error', err instanceof Error ? err.message : String(err))
            emit('close')
        }
    },
)

async function copy() {
    try {
        await navigator.clipboard.writeText(script.value)
        pushToast('success', '已复制')
    } catch {
        pushToast('error', '复制失败，请检查浏览器剪贴板权限')
    }
}
</script>

<template>
    <ModalShell
        :open="pool !== null"
        :title="`「${pool?.name ?? ''}」的端口转发`"
        width="max-w-2xl"
        body-class="p-5"
        @close="emit('close')">
        <FormField label="在有公网 IP 的 PVE 主机上运行，加了地址要重新运行">
            <template #aside>
                <button type="button" class="act !text-primary" @click="copy">复制</button>
            </template>
            <pre class="num max-h-[55vh] overflow-auto rounded-md bg-base-200 px-3.5 py-3 text-[12px] leading-relaxed">{{
                script
            }}</pre>
        </FormField>
    </ModalShell>
</template>
