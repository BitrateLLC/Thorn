<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import type {
    AdoptIdcMachineReq,
    IdcFoundMachine,
    IdcImageView,
    IdcPoolView,
    IdcProductView,
} from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import { formatPrice } from '@thorn/shared/utils/price'
import FormField from '@thorn/ui/FormField.vue'
import Select from '@thorn/ui/Select.vue'
import Switch from '@thorn/ui/Switch.vue'
import { useToast } from '@thorn/ui/useToast'
import IdcDialog from './IdcDialog.vue'

/** 把 PVE 里手动建的机器变成某个用户的云主机 */
const props = defineProps<{
    machine: IdcFoundMachine | null
    products: IdcProductView[]
    images: IdcImageView[]
    pools: IdcPoolView[]
    busy: boolean
}>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'submit', req: AdoptIdcMachineReq): void }>()

const { pushToast } = useToast()
/** 不指定镜像 */
const NONE = 0
const blank = () => ({
    username: '',
    name: '',
    product: undefined as number | undefined,
    image: NONE,
    windows: false,
    expires: '',
    /** 选中的 IP */
    ips: [] as { id: number; address: string }[],
})
const form = reactive(blank())
const free = ref<{ id: number; address: string; pool: string }[]>([])

const products = computed(() => props.products.filter((p) => p.container === props.machine?.container))
const images = computed(() => props.images.filter((i) => i.container === props.machine?.container))
const own = computed(() => props.machine?.known_addresses ?? [])
const unknown = computed(() => own.value.filter((a) => a.id === null).map((a) => a.address))
const taken = computed(() => own.value.filter((a) => a.id !== null && !a.free).map((a) => a.address))
/** 选了机器上没有的 IP：系统里要跟着改，不然会断网 */
const foreign = computed(() => form.ips.filter((ip) => !own.value.some((a) => a.id === ip.id)).map((ip) => ip.address))

watch(
    () => props.machine,
    async (m) => {
        if (!m) return
        Object.assign(form, blank(), {
            name: m.name,
            product: products.value[0]?.id,
            ips: m.known_addresses.flatMap((a) => (a.free && a.id !== null ? [{ id: a.id, address: a.address }] : [])),
        })
        free.value = []
        const lists = await Promise.all(
            props.pools.map(async (p) => {
                const list = await idcApi.addresses(p.id).catch(() => [])
                return list
                    .filter((a) => a.instance_id === null)
                    .map((a) => ({ id: a.id, address: a.address, pool: p.name }))
            }),
        )
        if (props.machine === m) free.value = lists.flat()
    },
)

const more = computed(() =>
    free.value
        .filter((a) => !form.ips.some((ip) => ip.id === a.id))
        .map((a) => ({ value: a.id, label: `${a.address}（${a.pool}）` })),
)
function add(id: unknown) {
    const ip = free.value.find((a) => a.id === Number(id))
    if (ip) form.ips.push({ id: ip.id, address: ip.address })
}

function submit() {
    if (!props.machine) return
    if (!form.product) return pushToast('warning', '请选择产品')
    if (!form.ips.length) return pushToast('warning', '请至少选择一个 IP')
    emit('submit', {
        vmid: props.machine.vmid,
        username: form.username.trim(),
        product_id: form.product,
        image_id: form.image || null,
        windows: form.windows,
        name: form.name.trim(),
        address_ids: form.ips.map((ip) => ip.id),
        expires_at: form.expires ? Math.floor(new Date(`${form.expires}T23:59:59`).getTime() / 1000) : null,
    })
}
</script>

<template>
    <IdcDialog
        :open="machine !== null"
        :title="`接管「${machine?.name || machine?.vmid || ''}」`"
        action="接管"
        width="max-w-xl"
        :busy="busy"
        @close="emit('close')"
        @submit="submit">
        <p class="text-[12.5px] leading-relaxed text-base-content/65">
            接管时机器不会停，配置保持原样；带宽、流量、性能限制和防火墙改按产品和面板的设置。之后在面板里删除它，PVE 上的机器也会删除。
        </p>
        <div class="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
            <FormField label="用户名" for="adopt-user" required>
                <input
                    id="adopt-user"
                    v-model="form.username"
                    class="input input-sm w-full"
                    autocomplete="off"
                    data-autofocus
                    required />
            </FormField>
            <FormField label="云主机名称" for="adopt-name">
                <input id="adopt-name" v-model="form.name" class="input input-sm w-full" maxlength="60" />
            </FormField>
            <FormField label="产品" class="sm:col-span-2" required>
                <Select
                    v-model="form.product"
                    class="w-full"
                    :placeholder="machine?.container ? '这个集群没有容器产品' : '这个集群没有虚拟机产品'"
                    :options="
                        products.map((p) => ({
                            value: p.id,
                            label: `${p.name}（${formatPrice(p.price_cents, p.currency)}/月）`,
                        }))
                    " />
            </FormField>
            <FormField label="对应的镜像">
                <Select
                    v-model="form.image"
                    class="w-full"
                    :options="[
                        { value: NONE, label: '不指定' },
                        ...images.map((i) => ({ value: i.id, label: i.name })),
                    ]" />
            </FormField>
            <FormField label="到期日期" for="adopt-expires">
                <template #aside>
                    <span v-if="!form.expires" class="text-[11.5px] text-base-content/50">永久</span>
                    <button v-else type="button" class="act" @click="form.expires = ''">改为永久</button>
                </template>
                <input id="adopt-expires" v-model="form.expires" type="date" class="input input-sm num w-full" />
            </FormField>
            <label
                v-if="form.image === NONE && !machine?.container"
                class="flex cursor-pointer items-center gap-2 text-[12.5px] sm:col-span-2">
                <Switch v-model="form.windows" size="xs" label="Windows 系统" />
                系统是 Windows
            </label>
            <FormField label="IP" class="sm:col-span-2" required>
                <ul v-if="form.ips.length" class="mb-2 flex flex-wrap gap-2">
                    <li
                        v-for="ip in form.ips"
                        :key="ip.id"
                        class="num flex h-8 items-center gap-2 rounded-md border border-base-300 pr-1.5 pl-3 text-[13px]">
                        {{ ip.address }}
                        <button
                            type="button"
                            class="act !text-error"
                            :aria-label="`移除 ${ip.address}`"
                            @click="form.ips = form.ips.filter((x) => x.id !== ip.id)">
                            移除
                        </button>
                    </li>
                </ul>
                <Select
                    :key="form.ips.length"
                    class="w-full"
                    :placeholder="more.length ? '从 IP 池里添加' : 'IP 池里没有空闲地址'"
                    :options="more"
                    :disabled="!more.length"
                    @update:model-value="add" />
            </FormField>
        </div>
        <div v-if="unknown.length || taken.length || foreign.length" class="flex flex-col gap-1.5 text-[12.5px] text-warning">
            <p v-if="unknown.length">
                机器上的 {{ unknown.join('、') }} 不在任何 IP 池里。要保留它，先加到 IP 池再接管。
            </p>
            <p v-if="taken.length">机器上的 {{ taken.join('、') }} 在面板里已经分给了别的云主机。</p>
            <p v-if="foreign.length">
                {{ foreign.join('、') }} 现在不在这台机器上。接管后只放行选中的 IP，系统里要跟着改，用 cloud-init 的重启一次就好。
            </p>
        </div>
    </IdcDialog>
</template>
