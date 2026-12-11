<script setup lang="ts">
import { ref, watch } from 'vue'
import { useToast } from '../../composables/useToast'
import type { PaymentProviderInfo, SubPlanView } from '../../shared/api/models'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'
import { formatBytes } from '../../shared/utils/format'
import { formatPrice } from '../../shared/utils/price'
import Select from '../ui/Select.vue'

const props = defineProps<{
    plans: SubPlanView[]
    providers: PaymentProviderInfo[]
    currentPlanId: number | null
}>()
const emit = defineEmits<{
    /** paid 为 false 表示订单已创建，等待支付 */
    (e: 'ordered', paid: boolean): void
}>()

const { pushToast } = useToast()
const provider = ref('manual')
const orderingId = ref<number | null>(null)

watch(
    () => props.providers,
    (list) => {
        if (list.length > 0 && !list.some((p) => p.code === provider.value)) provider.value = list[0].code
    },
    { immediate: true },
)

async function buy(plan: SubPlanView) {
    orderingId.value = plan.id
    try {
        const order = await subscriptionApi.createMyOrder(plan.id, provider.value)
        const paid = order.status === 'paid'
        if (paid) pushToast('success', `套餐「${plan.name}」已开通，现在可以导入订阅链接！`)
        else pushToast('info', order.payment_instructions || `订单 ${order.order_no} 已创建，等待支付确认`)
        emit('ordered', paid)
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        orderingId.value = null
    }
}
</script>

<template>
    <section v-if="plans.length === 0" class="portal-card px-6 py-20 text-center">
        <h2 class="text-[18px] font-semibold">暂未上架套餐</h2>
        <p class="mt-2 text-[14.5px] text-base-content/60">管理员上架后，这里会展示可购买的套餐。</p>
    </section>

    <div v-else class="flex flex-col gap-5">
        <div v-if="providers.length > 1" class="flex flex-wrap items-center gap-3 text-[14px]">
            <span class="text-base-content/60">支付方式</span>
            <Select
                v-model="provider"
                size="md"
                class="w-64"
                :options="providers.map((p) => ({ value: p.code, label: p.name }))" />
        </div>
        <div class="grid grid-cols-1 gap-5 sm:grid-cols-2 lg:grid-cols-3">
            <div
                v-for="plan in plans"
                :key="plan.id"
                class="flex flex-col rounded-2xl border p-5 transition-all hover:-translate-y-0.5 hover:shadow-[0_18px_40px_-24px_rgba(30,64,175,0.45)]"
                :class="
                    currentPlanId === plan.id
                        ? 'border-primary/50 bg-primary/[0.03] ring-1 ring-primary/20'
                        : 'border-base-300 bg-base-100'
                ">
                <div class="flex items-center gap-2">
                    <span class="truncate text-[16.5px] font-semibold">{{ plan.name }}</span>
                    <span
                        v-if="currentPlanId === plan.id"
                        class="shrink-0 rounded-md bg-primary/10 px-2 py-0.5 text-[11.5px] font-medium text-primary">
                        当前套餐
                    </span>
                </div>
                <p class="mt-1.5 line-clamp-2 text-[13px] leading-relaxed text-base-content/55">
                    {{ plan.description || '多客户端订阅 · 支持链式 Relay' }}
                </p>

                <div class="mt-4 flex items-baseline gap-1">
                    <span class="num text-[30px] leading-none font-semibold tracking-tight">
                        {{ formatPrice(plan.price_cents, plan.currency) }}
                    </span>
                    <span class="text-[13px] text-base-content/50">
                        / {{ plan.duration_days === 0 ? '永久' : `${plan.duration_days} 天` }}
                    </span>
                </div>

                <ul class="mt-4 flex flex-col gap-2 text-[13.5px] text-base-content/75">
                    <li
                        v-for="line in [
                            `流量 ${plan.traffic_limit_bytes ? formatBytes(plan.traffic_limit_bytes) : '不限'}`,
                            `${plan.endpoint_count} 条可用线路`,
                            plan.device_limit ? `同时 ${plan.device_limit} 台设备` : '设备数量不限',
                        ]"
                        :key="line"
                        class="flex items-center gap-2">
                        <svg
                            viewBox="0 0 24 24"
                            class="h-4 w-4 shrink-0 text-primary"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="2.2"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true">
                            <path d="m5 12.5 4.5 4.5L19 7.5" />
                        </svg>
                        {{ line }}
                    </li>
                </ul>

                <button
                    type="button"
                    class="mt-5 inline-flex h-11 w-full items-center justify-center gap-1.5 rounded-xl text-[14.5px] font-medium transition-all"
                    :class="
                        currentPlanId === plan.id
                            ? 'border border-base-300 bg-base-100 text-base-content/75 hover:border-primary/40 hover:text-primary'
                            : 'bg-primary text-primary-content hover:opacity-90'
                    "
                    :disabled="orderingId === plan.id"
                    @click="buy(plan)">
                    <span v-if="orderingId === plan.id" class="loading loading-spinner loading-xs" />
                    {{ currentPlanId === plan.id ? '续费此套餐' : plan.price_cents <= 0 ? '免费开通' : '立即购买' }}
                </button>
            </div>
        </div>
    </div>
</template>
