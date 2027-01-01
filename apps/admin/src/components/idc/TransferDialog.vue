<script setup lang="ts">
import { ref, watch } from 'vue'
import type { IdcAdminInstanceView } from '@thorn/api/models'
import FormField from '@thorn/ui/FormField.vue'
import IdcDialog from './IdcDialog.vue'

/** 把一台云主机过户给另一个用户 */
const props = defineProps<{ server: IdcAdminInstanceView | null; busy: boolean }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'submit', username: string): void }>()

const username = ref('')
watch(
    () => props.server?.id,
    () => (username.value = ''),
)
</script>

<template>
    <IdcDialog
        :open="server !== null"
        :title="`过户「${server?.name ?? ''}」`"
        action="过户"
        width="max-w-sm"
        :busy="busy"
        @close="emit('close')"
        @submit="emit('submit', username.trim())">
        <FormField label="新用户的用户名" for="transfer-to" required>
            <input
                id="transfer-to"
                v-model="username"
                class="input input-sm w-full"
                autocomplete="off"
                data-autofocus
                required />
        </FormField>
        <ul class="list-disc space-y-1 pl-4 text-[12.5px] leading-relaxed text-base-content/65">
            <li>现在属于 {{ server?.username }}，剩余时间一起转走，自动续费会关闭，没付款的订单会取消。</li>
            <li>原用户可能还记得密码或留有 SSH 公钥，过户后请让新用户改掉。</li>
            <li v-if="server?.hourly_cents != null">按小时计费，新用户自己开启自动扣费后才会继续，否则已付的时间用完就停机。</li>
            <li v-if="server?.private_ip" class="text-error">还在私有网络里，要先退出才能过户。</li>
        </ul>
    </IdcDialog>
</template>
