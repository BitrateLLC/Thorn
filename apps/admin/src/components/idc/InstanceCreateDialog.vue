<script setup lang="ts">
import { computed, reactive, watch } from 'vue'
import type { CreateIdcInstanceReq, IdcImageView, IdcProductView } from '@thorn/api/models'
import { formatPrice } from '@thorn/shared/utils/price'
import { sizeText } from '@thorn/shared/utils/server'
import FormField from '@thorn/ui/FormField.vue'
import Select from '@thorn/ui/Select.vue'
import IdcDialog from './IdcDialog.vue'

/** 不经过订单，直接给用户开一台 */
const props = defineProps<{ open: boolean; products: IdcProductView[]; images: IdcImageView[]; busy: boolean }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'submit', req: CreateIdcInstanceReq): void }>()

const blank = () => ({
    username: '',
    product_id: undefined as number | undefined,
    image_id: undefined as number | undefined,
    name: '',
    expires: '',
})
const form = reactive(blank())
const product = computed(() => props.products.find((p) => p.id === form.product_id))
const usable = computed(() =>
    props.images.filter(
        (i) =>
            i.enabled &&
            i.container === (product.value?.container ?? false) &&
            i.min_disk_gb <= (product.value?.disk_gb ?? Infinity),
    ),
)

watch(
    () => props.open,
    (open) => {
        if (open) Object.assign(form, blank(), { product_id: props.products[0]?.id })
    },
)
watch(usable, (list) => {
    if (!list.some((i) => i.id === form.image_id)) form.image_id = list[0]?.id
})

function submit() {
    if (!form.product_id || !form.image_id) return
    emit('submit', {
        username: form.username.trim(),
        product_id: form.product_id,
        image_id: form.image_id,
        name: form.name.trim(),
        expires_at: form.expires ? Math.floor(new Date(`${form.expires}T23:59:59`).getTime() / 1000) : null,
    })
}
</script>

<template>
    <IdcDialog
        :open="open"
        title="开通云主机"
        action="开通"
        width="max-w-lg"
        :busy="busy || !form.image_id"
        @close="emit('close')"
        @submit="submit">
        <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
            <FormField label="用户名" for="new-user" required>
                <input
                    id="new-user"
                    v-model="form.username"
                    class="input input-sm w-full"
                    autocomplete="off"
                    data-autofocus
                    required />
            </FormField>
            <FormField label="云主机名称" for="new-name">
                <input id="new-name" v-model="form.name" class="input input-sm w-full" maxlength="60" placeholder="选填" />
            </FormField>
            <FormField label="产品" class="sm:col-span-2" required>
                <Select
                    v-model="form.product_id"
                    class="w-full"
                    :options="
                        products.map((p) => ({
                            value: p.id,
                            label: `${p.name}（${sizeText(p)}，${formatPrice(p.price_cents, p.currency)}/月）`,
                        }))
                    " />
            </FormField>
            <FormField label="系统" required>
                <Select
                    v-model="form.image_id"
                    class="w-full"
                    placeholder="没有可用的镜像"
                    :options="usable.map((i) => ({ value: i.id, label: i.name }))" />
            </FormField>
            <FormField label="到期日期" for="new-expires">
                <template #aside>
                    <span v-if="!form.expires" class="text-[11.5px] text-base-content/50">永久</span>
                    <button v-else type="button" class="act" @click="form.expires = ''">改为永久</button>
                </template>
                <input id="new-expires" v-model="form.expires" type="date" class="input input-sm num w-full" />
            </FormField>
        </div>
    </IdcDialog>
</template>
