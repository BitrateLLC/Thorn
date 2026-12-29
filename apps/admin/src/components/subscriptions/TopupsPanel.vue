<script setup lang="ts">
import { balanceApi } from '@thorn/api/balance'
import type { TopupView } from '@thorn/api/models'
import { useAuth } from '@thorn/shared/useAuth'
import { formatTimeAgo } from '@thorn/shared/utils/format'
import { formatMoney } from '@thorn/shared/utils/price'
import { TONE_CLASS, type Tone } from '@thorn/shared/utils/server'
import RowActions from '@thorn/ui/RowActions.vue'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useToast } from '@thorn/ui/useToast'

/** 用户给余额充值的订单 */
defineProps<{ topups: TopupView[] }>()
const emit = defineEmits<{ (e: 'changed'): void }>()

const { hasPermission: can } = useAuth()
const { confirm } = useConfirm()
const { pushToast } = useToast()

const STATUS: Record<TopupView['status'], { label: string; tone: Tone }> = {
    pending: { label: '待支付', tone: 'warning' },
    paid: { label: '已支付', tone: 'success' },
    cancelled: { label: '已取消', tone: 'muted' },
}

async function change(o: TopupView, paid: boolean) {
    const ok = await confirm({
        title: paid ? '确认收款，把钱加到用户余额？' : '取消这个充值订单？',
        details: [
            { label: '订单号', value: o.order_no },
            { label: '用户', value: o.username },
            { label: '金额', value: formatMoney(o.amount_cents, o.currency) },
        ],
        action: paid ? '确认收款' : '取消订单',
        cancel: '返回',
        danger: !paid,
    })
    if (!ok) return
    try {
        await (paid ? balanceApi.confirm(o.order_no) : balanceApi.cancel(o.order_no))
        pushToast('success', paid ? '已确认收款' : '已取消订单')
        emit('changed')
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}
</script>

<template>
    <section class="panel overflow-hidden">
        <div v-if="topups.length === 0" class="py-12 text-center text-[13px] text-base-content/55">还没有充值订单</div>
        <div v-else class="overflow-x-auto">
            <table class="table table-sm w-full text-[13px]">
                <thead>
                    <tr class="border-b border-base-300/60 text-[12px] text-base-content/60">
                        <th>订单号</th>
                        <th>用户</th>
                        <th>金额</th>
                        <th>渠道</th>
                        <th>状态</th>
                        <th>时间</th>
                        <th class="text-right">操作</th>
                    </tr>
                </thead>
                <tbody>
                    <tr v-for="o in topups" :key="o.order_no" class="border-b border-base-300/40">
                        <td class="num font-medium">{{ o.order_no }}</td>
                        <td>
                            {{ o.username }}
                            <span v-if="o.user_id === null" class="text-base-content/55">（已删除）</span>
                        </td>
                        <td class="num font-medium">{{ formatMoney(o.amount_cents, o.currency) }}</td>
                        <td class="num text-[12px]">{{ o.payment_provider }}</td>
                        <td>
                            <span
                                class="rounded-full px-2.5 py-0.5 text-[12px] font-medium whitespace-nowrap"
                                :class="TONE_CLASS[STATUS[o.status].tone]">
                                {{ STATUS[o.status].label }}
                            </span>
                        </td>
                        <td class="num text-[12px] text-base-content/60">{{ formatTimeAgo(o.created_at) }}</td>
                        <td class="text-right">
                            <RowActions
                                :items="[
                                    {
                                        label: '确认收款',
                                        hidden: o.status === 'paid' || o.user_id === null || !can('orders:update'),
                                        onSelect: () => void change(o, true),
                                    },
                                    {
                                        label: '取消订单',
                                        danger: true,
                                        hidden: o.status !== 'pending' || !can('orders:update'),
                                        onSelect: () => void change(o, false),
                                    },
                                ]" />
                        </td>
                    </tr>
                </tbody>
            </table>
        </div>
    </section>
</template>
