<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import ModalShell from '../../components/layout/ModalShell.vue'
import ModuleHeader from '../../components/layout/ModuleHeader.vue'
import RowActions from '../../components/ui/RowActions.vue'
import { useAuth } from '../../composables/useAuth'
import { useConfirm } from '../../composables/useConfirm'
import { useToast } from '../../composables/useToast'
import { useI18n } from '../../i18n'
import type { TicketDetailView, TicketStatus, TicketView } from '../../shared/api/models'
import { ticketApi } from '../../shared/api/modules/tickets'
import { findModule } from '../../shared/constants/modules'
import { formatTimeAgo } from '../../shared/utils/format'

const route = useRoute()
const router = useRouter()
const { hasPermission: can } = useAuth()
const { t } = useI18n()
const { pushToast } = useToast()
const { confirm } = useConfirm()

/** 窄屏下的同级页面切换（用户管理 / 工单管理） */
const children = computed(() => (findModule('users')?.children ?? []).filter((c) => !c.permission || can(c.permission)))
const childId = computed(() => route.meta.child || 'tickets')

const STATUS: Record<TicketStatus, { label: string; tone: string }> = {
    open: { label: '待处理', tone: 'bg-warning/10 text-warning' },
    answered: { label: '已回复', tone: 'bg-success/10 text-success' },
    closed: { label: '已关闭', tone: 'bg-base-content/[0.07] text-base-content/55' },
}

const tickets = ref<TicketView[]>([])
const loading = ref(false)
/** 默认只看等客服处理的 */
const filter = ref<TicketStatus | 'all'>('open')

const counts = computed(() => {
    const c = { all: tickets.value.length, open: 0, answered: 0, closed: 0 }
    for (const tk of tickets.value) c[tk.status] += 1
    return c
})
const shown = computed(() =>
    filter.value === 'all' ? tickets.value : tickets.value.filter((tk) => tk.status === filter.value),
)

async function refreshAll() {
    loading.value = true
    try {
        tickets.value = await ticketApi.list()
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        loading.value = false
    }
}
onMounted(() => void refreshAll())

// ---- 工单对话 ----
const detail = ref<TicketDetailView | null>(null)
const reply = ref('')
const busy = ref(false)

async function open(tk: TicketView) {
    reply.value = ''
    try {
        detail.value = await ticketApi.get(tk.id)
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

function applyDetail(d: TicketDetailView) {
    detail.value = d
    tickets.value = tickets.value.map((tk) => (tk.id === d.ticket.id ? d.ticket : tk))
}

async function sendReply() {
    if (!detail.value) return
    const body = reply.value.trim()
    if (!body) {
        pushToast('warning', '请填写回复内容')
        return
    }
    busy.value = true
    try {
        applyDetail(await ticketApi.reply(detail.value.ticket.id, body))
        reply.value = ''
        pushToast('success', '已回复')
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        busy.value = false
    }
}

async function setStatus(status: 'open' | 'closed') {
    if (!detail.value) return
    busy.value = true
    try {
        applyDetail(await ticketApi.setStatus(detail.value.ticket.id, status))
        pushToast('info', status === 'closed' ? '工单已关闭' : '工单已重新打开')
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    } finally {
        busy.value = false
    }
}

async function remove() {
    if (!detail.value) return
    const tk = detail.value.ticket
    const ok = await confirm({
        title: `删除工单「${tk.subject}」？`,
        body: '对话记录会一起删除。',
        action: '删除',
        danger: true,
    })
    if (!ok) return
    try {
        await ticketApi.remove(tk.id)
        tickets.value = tickets.value.filter((x) => x.id !== tk.id)
        detail.value = null
        pushToast('info', '工单已删除')
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
    }
}

function fullTime(ts: number): string {
    return new Date(ts * 1000).toLocaleString('zh-CN', { hour12: false })
}
</script>

<template>
    <div class="flex min-h-full flex-col">
        <ModuleHeader :title="t('nav.tickets')">
            <template #actions>
                <button
                    type="button"
                    class="btn btn-ghost btn-xs h-7 min-h-7 px-2.5 text-[11.5px] font-normal"
                    :disabled="loading"
                    @click="refreshAll">
                    刷新
                </button>
            </template>
        </ModuleHeader>

        <!-- 窄屏子页切换 -->
        <div class="page-shell pt-4 md:hidden">
            <div class="glass-soft flex gap-1 rounded-lg p-1">
                <button
                    v-for="c in children"
                    :key="c.id"
                    type="button"
                    class="flex-1 rounded-md py-1.5 text-[13px] transition-colors"
                    :class="
                        childId === c.id
                            ? 'bg-base-content/[0.08] text-base-content'
                            : 'text-base-content/60 hover:text-base-content'
                    "
                    @click="router.push(c.path)">
                    {{ t(c.label) }}
                </button>
            </div>
        </div>

        <main class="page-shell flex flex-1 flex-col gap-4 pt-4 pb-5">
            <div class="glass-soft inline-flex w-fit gap-1 rounded-lg p-1">
                <button
                    v-for="f in [
                        { id: 'open', label: '待处理' },
                        { id: 'answered', label: '已回复' },
                        { id: 'closed', label: '已关闭' },
                        { id: 'all', label: '全部' },
                    ] as const"
                    :key="f.id"
                    type="button"
                    class="flex items-center gap-1.5 rounded-md px-3.5 py-1.5 text-[13px] transition-colors"
                    :class="
                        filter === f.id
                            ? 'bg-base-100 font-medium text-base-content shadow-sm'
                            : 'text-base-content/60 hover:text-base-content'
                    "
                    :aria-pressed="filter === f.id"
                    @click="filter = f.id">
                    {{ f.label }}
                    <span class="num text-[11px] text-base-content/45">{{ counts[f.id] }}</span>
                </button>
            </div>

            <section class="panel overflow-hidden">
                <div v-if="shown.length === 0" class="py-12 text-center text-[12px] text-base-content/55">
                    {{ loading ? '加载中…' : filter === 'open' ? '没有等待处理的工单。' : '暂无工单。' }}
                </div>
                <div v-else class="overflow-x-auto">
                    <table class="table table-sm w-full text-[13px]">
                        <thead>
                            <tr class="border-b border-base-300/60 text-[12px] text-base-content/60">
                                <th>标题</th>
                                <th>用户</th>
                                <th>状态</th>
                                <th>消息</th>
                                <th>最近更新</th>
                                <th class="text-right">操作</th>
                            </tr>
                        </thead>
                        <tbody>
                            <tr
                                v-for="tk in shown"
                                :key="tk.id"
                                class="cursor-pointer border-b border-base-300/40 hover:bg-base-content/[0.03]"
                                @click="open(tk)">
                                <td>
                                    <div class="font-medium">{{ tk.subject }}</div>
                                    <div class="sub num text-[10.5px]">#{{ tk.id }}</div>
                                </td>
                                <td>
                                    <div>{{ tk.display_name || tk.username }}</div>
                                    <div class="sub num text-[12px]">{{ tk.username }}</div>
                                </td>
                                <td>
                                    <span
                                        class="rounded-full px-2 py-0.5 text-[12px] font-medium"
                                        :class="STATUS[tk.status].tone">
                                        {{ STATUS[tk.status].label }}
                                    </span>
                                </td>
                                <td class="num text-[11.5px]">{{ tk.message_count }}</td>
                                <td class="sub num text-[12px]">{{ formatTimeAgo(tk.updated_at) }}</td>
                                <td class="text-right" @click.stop>
                                    <RowActions
                                        :items="[
                                            {
                                                label: tk.status === 'open' && can('tickets:update') ? '处理' : '查看',
                                                onSelect: () => open(tk),
                                            },
                                        ]" />
                                </td>
                            </tr>
                        </tbody>
                    </table>
                </div>
            </section>
        </main>

        <ModalShell
            :open="detail !== null"
            :title="detail ? detail.ticket.subject : ''"
            :subtitle="
                detail
                    ? `#${detail.ticket.id} · ${detail.ticket.display_name || detail.ticket.username}（${detail.ticket.username}）· ${STATUS[detail.ticket.status].label}`
                    : ''
            "
            width="max-w-2xl"
            @close="detail = null">
            <div v-if="detail" class="flex flex-col gap-3">
                <div
                    v-for="m in detail.messages"
                    :key="m.id"
                    class="flex flex-col gap-1"
                    :class="m.is_staff ? 'items-end' : 'items-start'">
                    <div class="sub text-[11px]">
                        {{ m.is_staff ? `客服 · ${m.author}` : m.author }} · {{ fullTime(m.created_at) }}
                    </div>
                    <div
                        class="max-w-[85%] rounded-xl px-3.5 py-2.5 text-[13px] leading-relaxed whitespace-pre-wrap break-words"
                        :class="m.is_staff ? 'bg-primary/10' : 'bg-base-200/70'">
                        {{ m.body }}
                    </div>
                </div>

                <div v-if="can('tickets:update')" class="mt-1 flex flex-col gap-2">
                    <label class="field-label !mb-0" for="ticket-reply">
                        {{ detail.ticket.status === 'closed' ? '回复（会重新打开工单）' : '回复' }}
                    </label>
                    <textarea
                        id="ticket-reply"
                        v-model="reply"
                        rows="4"
                        maxlength="5000"
                        class="textarea textarea-sm w-full text-[13px] leading-relaxed"
                        placeholder="回复用户…"
                        data-autofocus />
                </div>
            </div>
            <template #footer>
                <button
                    v-if="can('tickets:delete')"
                    type="button"
                    class="btn btn-ghost btn-sm mr-auto h-8 min-h-8 text-error"
                    @click="remove">
                    删除
                </button>
                <template v-if="detail && can('tickets:update')">
                    <button
                        v-if="detail.ticket.status === 'closed'"
                        type="button"
                        class="btn btn-ghost btn-sm h-8 min-h-8"
                        :disabled="busy"
                        @click="setStatus('open')">
                        重新打开
                    </button>
                    <button
                        v-else
                        type="button"
                        class="btn btn-ghost btn-sm h-8 min-h-8"
                        :disabled="busy"
                        @click="setStatus('closed')">
                        关闭工单
                    </button>
                    <button
                        type="button"
                        class="btn btn-primary btn-sm h-8 min-h-8"
                        :disabled="busy"
                        @click="sendReply">
                        <span v-if="busy" class="loading loading-spinner loading-xs" />
                        发送回复
                    </button>
                </template>
                <button v-else type="button" class="btn btn-ghost btn-sm h-8 min-h-8" @click="detail = null">
                    关闭
                </button>
            </template>
        </ModalShell>
    </div>
</template>
