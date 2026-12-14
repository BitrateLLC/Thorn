<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useToast } from '../../composables/useToast'
import { useI18n } from '../../i18n'
import { errorText } from '../../i18n/server'
import type { TicketDetailView, TicketStatus, TicketView } from '../../shared/api/models'
import { ticketApi } from '../../shared/api/modules/tickets'
import { formatClock, formatDay } from '../../shared/utils/format'
import ModalShell from '../layout/ModalShell.vue'
import FormField from '../ui/FormField.vue'

/** 用户中心的工单：列表、新建、对话与关闭。回复已关闭的工单会重新打开它。 */
const { pushToast } = useToast()
const { t, tn } = useI18n()

const STATUS_TONE: Record<TicketStatus, string> = {
    open: 'bg-warning/10 text-warning',
    answered: 'bg-success/10 text-success',
    closed: 'bg-base-200 text-base-content/60',
}

const tickets = ref<TicketView[]>([])
const ready = ref(false)
const detail = ref<TicketDetailView | null>(null)

async function load() {
    try {
        tickets.value = await ticketApi.listMine()
    } catch (err) {
        pushToast('error', errorText(err))
    } finally {
        ready.value = true
    }
}
onMounted(() => void load())

async function open(tk: TicketView) {
    reply.value = ''
    try {
        detail.value = await ticketApi.getMine(tk.id)
    } catch (err) {
        pushToast('error', errorText(err))
    }
}

function applyDetail(d: TicketDetailView) {
    detail.value = d
    const rest = tickets.value.filter((tk) => tk.id !== d.ticket.id)
    tickets.value = [d.ticket, ...rest].sort((a, b) => b.updated_at - a.updated_at)
}

// ---- 新建 ----
const creating = ref(false)
const subject = ref('')
const body = ref('')
const submitting = ref(false)

function openCreate() {
    subject.value = ''
    body.value = ''
    creating.value = true
}

async function submit() {
    if (!subject.value.trim() || !body.value.trim()) {
        pushToast('warning', t('portal.ticket.required'))
        return
    }
    submitting.value = true
    try {
        const d = await ticketApi.create(subject.value.trim(), body.value.trim())
        creating.value = false
        applyDetail(d)
        pushToast('success', t('portal.ticket.created'))
    } catch (err) {
        pushToast('error', errorText(err))
    } finally {
        submitting.value = false
    }
}

// ---- 对话 ----
const reply = ref('')
const sending = ref(false)

async function send() {
    if (!detail.value || !reply.value.trim()) return
    sending.value = true
    try {
        applyDetail(await ticketApi.replyMine(detail.value.ticket.id, reply.value.trim()))
        reply.value = ''
        pushToast('success', t('portal.ticket.sent'))
    } catch (err) {
        pushToast('error', errorText(err))
    } finally {
        sending.value = false
    }
}

async function closeTicket() {
    if (!detail.value) return
    try {
        applyDetail(await ticketApi.closeMine(detail.value.ticket.id))
        pushToast('info', t('portal.ticket.closed'))
    } catch (err) {
        pushToast('error', errorText(err))
    }
}
</script>

<template>
    <!-- 对话 -->
    <section v-if="detail" class="portal-card">
        <div class="portal-card-head">
            <div class="flex min-w-0 items-center gap-3">
                <button type="button" class="portal-btn-ghost -ml-2 shrink-0" @click="detail = null">
                    ← {{ t('portal.ticket.back') }}
                </button>
                <h2 class="portal-card-title truncate">{{ detail.ticket.subject }}</h2>
                <span
                    class="shrink-0 rounded-full px-2.5 py-0.5 text-[12.5px] font-medium"
                    :class="STATUS_TONE[detail.ticket.status]">
                    {{ t(`portal.ticket.status.${detail.ticket.status}`) }}
                </span>
            </div>
            <button
                v-if="detail.ticket.status !== 'closed'"
                type="button"
                class="portal-btn-ghost !text-base-content/65"
                @click="closeTicket">
                {{ t('portal.ticket.close') }}
            </button>
        </div>

        <div class="flex flex-col gap-4 px-6 py-5">
            <div
                v-for="m in detail.messages"
                :key="m.id"
                class="flex flex-col gap-1"
                :class="m.is_staff ? 'items-start' : 'items-end'">
                <span class="text-[12.5px] text-base-content/50">
                    {{ m.is_staff ? t('portal.ticket.staff') : t('portal.ticket.you') }} · {{ formatDay(m.created_at) }}
                    {{ formatClock(m.created_at) }}
                </span>
                <div
                    class="max-w-[85%] rounded-2xl px-4 py-3 text-[14.5px] leading-relaxed whitespace-pre-wrap break-words"
                    :class="m.is_staff ? 'bg-base-200/80' : 'bg-primary/10'">
                    {{ m.body }}
                </div>
            </div>
        </div>

        <form class="flex flex-col gap-3 border-t border-base-300/60 px-6 py-4" @submit.prevent="send">
            <textarea
                v-model="reply"
                rows="3"
                maxlength="5000"
                class="textarea w-full text-[14.5px] leading-relaxed"
                :aria-label="t('portal.ticket.replyPh')"
                :placeholder="
                    detail.ticket.status === 'closed' ? t('portal.ticket.replyClosed') : t('portal.ticket.replyPh')
                " />
            <div class="flex justify-end">
                <button type="submit" class="portal-btn-primary" :disabled="sending || !reply.trim()">
                    <span v-if="sending" class="loading loading-spinner loading-xs" />
                    {{ t('portal.ticket.send') }}
                </button>
            </div>
        </form>
    </section>

    <!-- 列表 -->
    <template v-else>
        <section v-if="ready && tickets.length === 0" class="portal-card px-6 py-20 text-center">
            <h2 class="text-[18px] font-semibold">{{ t('portal.ticket.empty') }}</h2>
            <p class="mt-2 text-[14.5px] text-base-content/60">{{ t('portal.ticket.emptyHint') }}</p>
            <button type="button" class="portal-btn-primary mt-6" @click="openCreate">
                {{ t('portal.ticket.new') }}
            </button>
        </section>

        <div v-else-if="ready" class="flex flex-col gap-4">
            <div class="flex justify-end">
                <button type="button" class="portal-btn-primary" @click="openCreate">
                    + {{ t('portal.ticket.new') }}
                </button>
            </div>
            <ul class="portal-card divide-y divide-base-300/60">
                <li v-for="tk in tickets" :key="tk.id">
                    <button
                        type="button"
                        class="flex w-full flex-wrap items-center gap-x-5 gap-y-2 px-6 py-4.5 text-left transition-colors hover:bg-base-content/[0.025]"
                        @click="open(tk)">
                        <div class="min-w-0 flex-1 basis-60">
                            <div class="flex items-center gap-2.5">
                                <span class="truncate text-[15px] font-medium">{{ tk.subject }}</span>
                                <span
                                    class="shrink-0 rounded-full px-2.5 py-0.5 text-[12.5px] font-medium"
                                    :class="STATUS_TONE[tk.status]">
                                    {{ t(`portal.ticket.status.${tk.status}`) }}
                                </span>
                            </div>
                            <div class="num mt-1 text-[13px] text-base-content/55">
                                #{{ tk.id }} · {{ tn('portal.ticket.messages', tk.message_count) }} ·
                                {{ formatDay(tk.updated_at) }} {{ formatClock(tk.updated_at) }}
                            </div>
                        </div>
                        <span class="text-[18px] text-base-content/35" aria-hidden="true">›</span>
                    </button>
                </li>
            </ul>
        </div>
    </template>

    <ModalShell
        :open="creating"
        :title="t('portal.ticket.new')"
        width="max-w-lg"
        body-class="px-5 py-5"
        @close="creating = false">
        <form id="portal-ticket-form" class="flex flex-col gap-4" novalidate @submit.prevent="submit">
            <FormField size="md" :label="t('portal.ticket.subject')" for="ticket-subject">
                <input
                    id="ticket-subject"
                    v-model="subject"
                    data-autofocus
                    type="text"
                    maxlength="100"
                    class="input auth-input w-full"
                    :placeholder="t('portal.ticket.subjectPh')" />
            </FormField>
            <FormField size="md" :label="t('portal.ticket.body')" for="ticket-body">
                <textarea
                    id="ticket-body"
                    v-model="body"
                    rows="6"
                    maxlength="5000"
                    class="textarea w-full text-[14.5px] leading-relaxed"
                    :placeholder="t('portal.ticket.bodyPh')" />
            </FormField>
        </form>
        <template #footer>
            <button type="button" class="btn btn-ghost btn-sm h-9 min-h-9" @click="creating = false">
                {{ t('common.cancel') }}
            </button>
            <button
                type="submit"
                form="portal-ticket-form"
                class="btn btn-primary btn-sm h-9 min-h-9"
                :disabled="submitting">
                <span v-if="submitting" class="loading loading-spinner loading-xs" />
                {{ t('portal.ticket.submit') }}
            </button>
        </template>
    </ModalShell>
</template>
