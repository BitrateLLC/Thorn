<script setup lang="ts">
import { reactive, watch } from 'vue'
import type { IdcAdminInstanceView, IdcSize, UpdateIdcInstanceReq } from '@thorn/api/models'
import { sizeOf } from '@thorn/shared/utils/server'
import FormField from '@thorn/ui/FormField.vue'
import NumberInput from '@thorn/ui/NumberInput.vue'
import Switch from '@thorn/ui/Switch.vue'
import IdcDialog from './IdcDialog.vue'
import SizeFields from './SizeFields.vue'

/** 改一台云主机的配置、续费价格和到期时间 */
const props = defineProps<{ server: IdcAdminInstanceView | null; busy: boolean }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'submit', req: UpdateIdcInstanceReq): void }>()

const form = reactive({ size: {} as IdcSize, price: null as number | null, expires: '', held: false, smtp: false })

/** 当地日期，YYYY-MM-DD */
const day = (secs: number) => {
    const d = new Date(secs * 1000)
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}

watch(
    () => props.server?.id,
    () => {
        const s = props.server
        if (!s) return
        form.size = sizeOf(s)
        form.price = s.price_cents / 100
        form.expires = s.expires_at === null ? '' : day(s.expires_at)
        form.held = s.held
        form.smtp = s.allow_smtp
    },
)

function submit() {
    const s = props.server
    if (!s) return
    let expires_at: number | null = null
    if (form.expires) {
        // 日期没动就保留原来的时刻
        const same = s.expires_at !== null && day(s.expires_at) === form.expires
        expires_at = same ? s.expires_at : Math.floor(new Date(`${form.expires}T23:59:59`).getTime() / 1000)
    }
    emit('submit', {
        ...form.size,
        price_cents: Math.round((form.price ?? 0) * 100),
        expires_at,
        held: form.held,
        allow_smtp: form.smtp,
    })
}
</script>

<template>
    <IdcDialog
        :open="server !== null"
        :title="`编辑「${server?.name ?? ''}」`"
        :busy="busy"
        @close="emit('close')"
        @submit="submit">
        <template #aside>
            <label class="flex cursor-pointer items-center gap-2 text-[12.5px]">
                <Switch v-model="form.held" size="xs" label="停用" />
                停用（关机且用户不能操作）
            </label>
            <label class="mt-2 flex cursor-pointer items-center gap-2 text-[12.5px]">
                <Switch v-model="form.smtp" size="xs" label="放行 25 端口" />
                放行 25 端口（发邮件）
            </label>
        </template>
        <SizeFields v-if="server" v-model="form.size" :min-disk="server.disk_gb" />
        <div class="grid grid-cols-2 gap-3.5">
            <FormField label="每月价格" for="edit-price" required>
                <NumberInput id="edit-price" v-model="form.price" :step="0.01" :unit="server?.currency" />
            </FormField>
            <FormField label="到期日期" for="edit-expires">
                <template #aside>
                    <span v-if="!form.expires" class="text-[11.5px] text-base-content/50">永久</span>
                    <button v-else type="button" class="act" @click="form.expires = ''">改为永久</button>
                </template>
                <input id="edit-expires" v-model="form.expires" type="date" class="input input-sm num w-full" />
            </FormField>
        </div>
    </IdcDialog>
</template>
