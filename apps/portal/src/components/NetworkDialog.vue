<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from '@thorn/i18n'
import type { IdcInstanceAddress, IdcInstanceView, PaymentProviderInfo } from '@thorn/api/models'
import { myIdcApi } from '@thorn/api/idc'
import { formatPrice } from '@thorn/shared/utils/price'
import { busyText, canAct } from '@thorn/shared/utils/server'
import { useConfirm } from '@thorn/ui/useConfirm'
import ModalShell from '@thorn/ui/ModalShell.vue'
import Switch from '@thorn/ui/Switch.vue'
import AddressCheckout from './AddressCheckout.vue'

/** 一台云主机的地址：加购、更换、移除，以及私有网络 */
const props = defineProps<{
    server: IdcInstanceView | null
    providers: PaymentProviderInfo[]
    sending: boolean
    change: (save: () => Promise<unknown>) => Promise<boolean>
}>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'ordered', paid: boolean): void }>()

const { t } = useI18n()
const { confirm } = useConfirm()
/** 正在买的：new 为加购，否则是要换掉的那个的编号 */
const buying = ref<'new' | number | null>(null)
watch(
    () => props.server?.id,
    () => (buying.value = null),
)

const offer = computed(() => props.server?.address_offer ?? null)
const locked = computed(() => props.sending || !props.server || !canAct(props.server))
const extras = computed(() => props.server?.addresses.filter((a) => a.extra).length ?? 0)
/** 永久的云主机没有剩余时间可算，不能自己加购 */
const canAdd = computed(() => offer.value?.price_cents != null && props.server!.expires_at !== null)
const canChange = (a: IdcInstanceAddress) => offer.value?.replace_cents != null && !a.nat && !a.address.includes(':')
const hasPrivate = computed(() => Boolean(props.server?.private_ip || props.server?.can.includes('private')))

async function drop(address: IdcInstanceAddress) {
    const { server } = props
    if (!server) return
    const ok = await confirm({
        title: t('portal.net.drop', { ip: address.address }),
        body: t('portal.net.dropBody'),
        action: t('portal.net.remove'),
        cancel: t('common.cancel'),
        danger: true,
    })
    if (ok) await props.change(() => myIdcApi.dropAddress(server.id, address.id))
}
</script>

<template>
    <ModalShell
        :open="server !== null && buying === null"
        :title="`${t('portal.net')} · ${server?.name ?? ''}`"
        width="max-w-lg"
        body-class="p-5"
        @close="emit('close')">
        <template v-if="server">
            <p v-if="busyText(server)" class="mb-3 flex items-center gap-2 text-[13.5px] text-warning">
                <span class="loading loading-spinner loading-xs" />
                {{ busyText(server) }}
            </p>
            <ul class="divide-y divide-base-300/60">
                <li v-for="a in server.addresses" :key="a.id" class="flex items-center gap-2 py-3">
                    <div class="min-w-0 flex-1">
                        <div class="num truncate text-[14px] font-medium">
                            {{ a.nat ? `${a.nat.ip}:${a.nat.first}-${a.nat.last}` : a.address }}
                        </div>
                        <div class="num truncate text-[12.5px] text-base-content/50">
                            {{
                                a.extra
                                    ? `${formatPrice(a.price_cents, server.currency)} / ${t('portal.term.month')}`
                                    : t('portal.net.primary')
                            }}
                        </div>
                    </div>
                    <button
                        v-if="canChange(a)"
                        type="button"
                        class="portal-btn-ghost"
                        :disabled="locked"
                        @click="buying = a.id">
                        {{ t('portal.net.change') }}
                    </button>
                    <button
                        v-if="a.extra"
                        type="button"
                        class="portal-btn-ghost !text-error hover:!bg-error/10"
                        :disabled="locked"
                        @click="drop(a)">
                        {{ t('portal.net.remove') }}
                    </button>
                </li>
            </ul>
            <template v-if="canAdd">
                <button
                    type="button"
                    class="portal-btn-primary mt-3 w-full"
                    :disabled="locked || extras >= offer!.max"
                    @click="buying = 'new'">
                    {{ t('portal.net.add') }}
                </button>
                <p class="mt-2 text-[12.5px] text-base-content/55">{{ t('portal.net.max', { n: offer!.max }) }}</p>
            </template>

            <section v-if="hasPrivate" class="mt-5 border-t border-base-300/60 pt-5">
                <label class="flex items-center gap-3" :class="locked ? 'opacity-60' : 'cursor-pointer'">
                    <span class="min-w-0 flex-1">
                        <span class="block text-[14px] font-medium">{{ t('server.private') }}</span>
                        <span v-if="server.private_ip" class="num block text-[12.5px] text-base-content/50">
                            {{ server.private_ip }}
                        </span>
                    </span>
                    <Switch
                        :model-value="server.private_ip !== null"
                        :disabled="locked"
                        :label="t('server.private')"
                        @update:model-value="(on: boolean) => void change(() => myIdcApi.setPrivate(server!.id, on))" />
                </label>
                <p class="mt-2 text-[12.5px] leading-relaxed text-base-content/55">
                    {{ t('server.private.hint') }}
                    <template v-if="server.firewall.closed">{{ t('server.private.closed') }}</template>
                </p>
            </section>
        </template>
    </ModalShell>
    <AddressCheckout
        :server="buying === null ? null : server"
        :address="server?.addresses.find((a) => a.id === buying) ?? null"
        :providers="providers"
        @close="buying = null"
        @ordered="emit('ordered', $event)" />
</template>
