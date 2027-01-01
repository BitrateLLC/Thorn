<script setup lang="ts">
import { computed, ref } from 'vue'
import { useAuth } from '@thorn/shared/useAuth'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useToast } from '@thorn/ui/useToast'
import type { IdcClusterView } from '@thorn/api/models'
import ModalShell from '@thorn/ui/ModalShell.vue'
import FormField from '@thorn/ui/FormField.vue'
import Switch from '@thorn/ui/Switch.vue'

/** 把集群接到面板：在 PVE 节点上安装 Orris 的命令 */
const props = defineProps<{ cluster: IdcClusterView | null; busy: boolean }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'rotate'): void }>()

const { hasPermission: can } = useAuth()
const { confirm } = useConfirm()
const { pushToast } = useToast()
const panel = ref(window.location.origin)
/** 多给一项权限，才能设置故障自动恢复 */
const ha = ref(false)

/** 没有修改权限时面板不下发密钥 */
const tokenHidden = computed(() => props.cluster !== null && !props.cluster.token)
const command = computed(
    () => `curl -fsSL https://raw.githubusercontent.com/BitrateLLC/Orris/main/install.sh | bash -s -- \\
  --panel-url "${panel.value.trim().replace(/\/+$/, '')}" \\
  --agent-id "${props.cluster?.agent_id ?? ''}" \\
  --token "${props.cluster?.token ?? '<密钥>'}"${ha.value ? ' \\\n  --ha' : ''}`,
)

async function copy(text: string) {
    try {
        await navigator.clipboard.writeText(text)
        pushToast('success', '已复制')
    } catch {
        pushToast('error', '复制失败，请检查浏览器剪贴板权限')
    }
}

async function rotate() {
    const ok = await confirm({
        title: `重置「${props.cluster?.name}」的密钥？`,
        body: '旧密钥马上失效，要在 PVE 上重新运行一次安装命令。',
        action: '重置密钥',
        danger: true,
    })
    if (ok) emit('rotate')
}
</script>

<template>
    <ModalShell
        :open="cluster !== null"
        :title="`接入「${cluster?.name ?? ''}」`"
        width="max-w-2xl"
        body-class="flex flex-col gap-5 p-5"
        @close="emit('close')">
        <template #head-actions>
            <span
                v-if="cluster"
                class="flex items-center gap-1.5 text-[12px]"
                :class="cluster.online ? 'text-success' : 'text-base-content/60'">
                <span class="dot" :class="cluster.online ? 'dot-live' : 'dot-error'" />
                {{ cluster.online ? '在线' : '等待连接' }}
            </span>
        </template>
        <FormField label="面板地址" for="connect-panel">
            <input id="connect-panel" v-model="panel" class="input input-sm num w-full" />
        </FormField>
        <label class="flex cursor-pointer items-center gap-2 text-[12.5px]">
            <Switch v-model="ha" size="xs" label="允许设置故障自动恢复" />
            允许设置故障自动恢复（要有多个节点和共享存储，会多给 Orris 一项 PVE 权限）
        </label>
        <FormField label="安装命令">
            <template #aside>
                <button type="button" class="act !text-primary" @click="copy(command)">复制</button>
            </template>
            <pre class="num overflow-x-auto rounded-md bg-base-200 px-3.5 py-3 text-[12px] leading-relaxed">{{
                command
            }}</pre>
        </FormField>
        <p v-if="tokenHidden" class="text-[12.5px] text-warning">你没有修改权限，看不到密钥</p>
        <template #footer>
            <button
                v-if="can('idc:update')"
                type="button"
                class="btn btn-ghost btn-sm mr-auto h-8 min-h-8 text-error"
                :disabled="busy"
                @click="rotate">
                重置密钥
            </button>
            <button type="button" class="btn btn-primary btn-sm h-8 min-h-8" @click="emit('close')">完成</button>
        </template>
    </ModalShell>
</template>
