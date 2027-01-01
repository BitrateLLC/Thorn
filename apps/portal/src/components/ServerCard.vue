<script setup lang="ts">
import { computed, ref } from 'vue'
import { useToast } from '@thorn/ui/useToast'
import { useI18n } from '@thorn/i18n'
import type { IdcInstanceView } from '@thorn/api/models'
import { myIdcApi } from '@thorn/api/idc'
import { formatBytes, formatClock, formatDay, formatUptime } from '@thorn/shared/utils/format'
import { accessText, canAct, diskText, jobText, memoryText, trafficLimit } from '@thorn/shared/utils/server'
import { formatPrice } from '@thorn/shared/utils/price'
import UsageBar from '@thorn/ui/UsageBar.vue'
import JobProgress from '@thorn/shared/servers/JobProgress.vue'
import StateTag from '@thorn/shared/servers/StateTag.vue'
import Switch from '@thorn/ui/Switch.vue'
import RowActions, { type RowAction } from '@thorn/ui/RowActions.vue'

export type ServerCommand =
    | 'start'
    | 'shutdown'
    | 'reboot'
    | 'stop'
    | 'reset'
    | 'renew'
    | 'upgrade'
    | 'console'
    | 'metrics'
    | 'password'
    | 'reinstall'
    | 'snapshots'
    | 'rename'
    | 'backups'
    | 'firewall'
    | 'rdns'
    | 'traffic'
    | 'disks'
    | 'network'
    | 'delete'
    | 'rescue'
    | 'autoRenew'
    | 'support'

/** 用户的一台云主机 */
const props = defineProps<{ server: IdcInstanceView; sending: boolean }>()
const emit = defineEmits<{ (e: 'command', command: ServerCommand): void }>()

const { t } = useI18n()
const { pushToast } = useToast()
const showPassword = ref(false)

const active = computed(() => props.server.status === 'active')
const usable = computed(() => active.value && !props.server.suspended)
const idle = computed(() => canAct(props.server) && !props.sending)
const expired = computed(() => props.server.expires_at !== null && props.server.expires_at * 1000 <= Date.now())

/** 用不了时说清楚为什么 */
const notice = computed(() => {
    const s = props.server
    if (s.status === 'waiting' || s.status === 'creating')
        return { tone: 'text-base-content/60', key: 'portal.server.waitingHint' }
    if (s.status === 'failed') return { tone: 'text-error', key: 'portal.server.failedHint' }
    if (s.suspended && !s.held && expired.value && s.hourly_cents !== null)
        return { tone: 'text-error', key: `portal.hourly.${s.auto_renew ? 'ended' : 'stopped'}` }
    if (s.suspended) return { tone: 'text-error', key: `portal.server.${expired.value ? 'expiredHint' : 'heldHint'}` }
    return null
})

const power = computed<{ command: ServerCommand; label: string }[]>(() =>
    !usable.value
        ? []
        : props.server.running
          ? [
                { command: 'console', label: t('server.console') },
                { command: 'reboot', label: jobText('reboot') },
                { command: 'shutdown', label: jobText('shutdown') },
            ]
          : [{ command: 'start', label: jobText('start') }],
)
const more = computed<RowAction[]>(() => {
    const item = (command: ServerCommand, label: string, hidden = false, danger = false): RowAction => ({
        label,
        hidden,
        danger,
        disabled: !idle.value,
        onSelect: () => emit('command', command),
    })
    const { running, snapshot_limit, snapshots, can, container, rescue, disks, disk_offer } = props.server
    const { isos, address_offer, addresses, private_ip, hourly_cents, held, status, job } = props.server
    const leave: RowAction = {
        ...item('delete', t('portal.hourly.delete'), hourly_cents === null || held || status === 'deleting', true),
        // 余额不够停机了也能删
        disabled: props.sending || job?.state === 'open',
    }
    if (!usable.value) return leave.hidden ? [] : [leave]
    const network = address_offer || private_ip || can.includes('private') || addresses.some((a) => a.extra)
    return [
        { ...item('metrics', t('server.metrics')), disabled: false },
        item('upgrade', t('portal.upgrade'), props.server.expires_at === null),
        { ...item('traffic', t('portal.traffic'), props.server.packs.length === 0), disabled: false },
        {
            ...item('disks', t('server.disk'), !disks.length && !(disk_offer && props.server.expires_at)),
            disabled: false,
        },
        { ...item('network', t('portal.net'), !network), disabled: false },
        item('snapshots', t('portal.server.snapshots'), snapshot_limit === 0 && snapshots.length === 0),
        { ...item('backups', t('server.backup'), !can.includes('backups')), disabled: false },
        { ...item('firewall', t('server.firewall'), !can.includes('firewall')), disabled: false },
        {
            ...item('rdns', t('server.rdns'), !can.includes('rdns') || props.server.addresses.every((a) => a.nat)),
            disabled: false,
        },
        item('password', jobText('set_password'), container || rescue),
        { ...item('rename', t('portal.server.rename')), disabled: false },
        item('rescue', jobText('start_rescue'), rescue || !(can.includes('rescue') || isos.length)),
        item('stop', jobText('stop'), !running),
        item('reset', jobText('reset'), !running),
        item('reinstall', jobText('reinstall'), rescue, true),
        leave,
    ]
})

const access = computed(() => {
    const { addresses, login, private_ip } = props.server
    const shared = addresses.find((a) => a.nat)?.nat
    return [
        ...accessText(props.server).map((value, i) => ({ label: i === 0 ? t('portal.server.ip') : '', value })),
        ...(shared ? [{ label: t('portal.server.ports'), value: `${shared.first + 2}-${shared.last}` }] : []),
        ...(private_ip ? [{ label: t('server.private'), value: private_ip }] : []),
        { label: t('portal.server.login'), value: login },
    ]
})
const trafficText = computed(() => {
    const limit = trafficLimit(props.server)
    return `${formatBytes(props.server.traffic_used)} / ${limit === null ? t('common.unlimited') : diskText(limit)}`
})
/** 最大的几个分区；引导分区之类的小分区不用看 */
const partitions = computed(() =>
    props.server.running
        ? props.server.filesystems
              .filter((f) => f.total >= 1024 ** 3)
              .sort((a, b) => b.total - a.total)
              .slice(0, 4)
        : [],
)
/** 过户来的按小时云主机，要新主人自己开启才继续扣费 */
const unpaid = computed(() => {
    const { hourly_cents, auto_renew, held, status } = props.server
    return hourly_cents !== null && !auto_renew && !held && status === 'active'
})
/** 能取消或者知道进度的操作才单独占一行，其他的看状态就够了 */
const progress = computed(() => {
    const { job } = props.server
    return job?.state === 'open' && (job.can_cancel || job.percent !== null)
})
const share = (used: number | null, total: number | null) =>
    used === null || !total ? null : Math.min(100, (used / total) * 100)

async function copy(text: string) {
    try {
        await navigator.clipboard.writeText(text)
        pushToast('success', t('portal.server.copied'))
    } catch {
        pushToast('error', t('portal.link.copyFailed'))
    }
}
</script>

<template>
    <li class="portal-card">
        <header class="flex flex-wrap items-center gap-x-4 gap-y-3 px-6 py-5">
            <div class="min-w-0 flex-1 basis-56">
                <div class="flex items-center gap-2.5">
                    <h2 class="truncate text-[17px] font-semibold tracking-tight">{{ server.name }}</h2>
                    <StateTag :server="server" />
                </div>
                <p class="num mt-1 text-[13px] text-base-content/55">
                    {{ [server.region, server.product_name, server.image_name].filter(Boolean).join(' · ') }}
                </p>
            </div>
            <div class="flex flex-wrap items-center gap-2">
                <button
                    v-for="p in power"
                    :key="p.command"
                    type="button"
                    class="portal-btn-outline disabled:opacity-45"
                    :disabled="!idle && p.command !== 'console'"
                    @click="emit('command', p.command)">
                    {{ p.label }}
                </button>
                <button
                    v-if="server.expires_at !== null && server.status !== 'deleting'"
                    type="button"
                    class="portal-btn-outline"
                    @click="emit('command', 'renew')">
                    {{ t(server.hourly_cents === null ? 'portal.server.renew' : 'portal.hourly.convert') }}
                </button>
                <button
                    v-if="server.held || server.status === 'failed'"
                    type="button"
                    class="portal-btn-outline"
                    @click="emit('command', 'support')">
                    {{ t('portal.ticket.new') }}
                </button>
                <RowActions :items="more" :label="t('portal.server.more')" />
            </div>
        </header>

        <JobProgress
            v-if="progress"
            class="border-t border-base-300/60 px-6 py-3"
            :server="server"
            :cancel="myIdcApi.cancel" />
        <div
            v-if="unpaid"
            class="flex flex-wrap items-center gap-3 border-t border-base-300/60 px-6 py-4 text-[14px]"
            :class="notice?.tone ?? 'text-warning'">
            {{ t(notice?.key ?? 'portal.hourly.unpaid') }}
            <button
                type="button"
                class="portal-btn-outline ml-auto"
                :disabled="sending"
                @click="emit('command', 'autoRenew')">
                {{ t('portal.hourly.keep') }}
            </button>
        </div>
        <p v-else-if="notice" class="border-t border-base-300/60 px-6 py-4 text-[14px]" :class="notice.tone">
            {{ t(notice.key) }}
        </p>
        <div
            v-else-if="server.rescue"
            class="flex flex-wrap items-center gap-3 border-t border-base-300/60 px-6 py-3 text-[13.5px] text-warning">
            {{ t('portal.server.rescueHint') }}
            <button
                type="button"
                class="act ml-auto !text-[13px] !text-primary disabled:opacity-45"
                :disabled="!idle"
                @click="emit('command', 'rescue')">
                {{ jobText('end_rescue') }}
            </button>
        </div>
        <p
            v-else-if="server.slowed || server.throttled || server.reboot_required"
            class="border-t border-base-300/60 px-6 py-3 text-[13.5px] text-warning">
            {{
                server.slowed
                    ? t('portal.server.slowed')
                    : server.throttled
                      ? t('portal.server.throttled', {
                            date: server.traffic_reset_at ? formatDay(server.traffic_reset_at) : '',
                        })
                      : t('portal.server.rebootRequired')
            }}
        </p>

        <div
            class="grid grid-cols-1 border-t border-base-300/60 md:grid-cols-2 md:divide-x md:divide-base-300/60"
            :class="!active && 'opacity-60'">
            <dl class="flex flex-col gap-2.5 px-6 py-5 text-[14px]">
                <div v-for="a in access" :key="a.value" class="flex items-center gap-3">
                    <dt class="w-20 shrink-0 text-base-content/55">{{ a.label }}</dt>
                    <dd class="num min-w-0 truncate font-medium">{{ a.value }}</dd>
                    <button
                        type="button"
                        class="act ml-auto shrink-0 !text-[13px] !text-primary"
                        @click="copy(a.value)">
                        {{ t('portal.server.copy') }}
                    </button>
                </div>
                <div v-if="server.password" class="flex items-center gap-3">
                    <dt class="w-20 shrink-0 text-base-content/55">{{ t('server.password') }}</dt>
                    <dd class="num min-w-0 truncate font-medium">
                        {{ showPassword ? server.password : '••••••••••••' }}
                    </dd>
                    <button
                        type="button"
                        class="act ml-auto shrink-0 !text-[13px] !text-primary"
                        @click="showPassword = !showPassword">
                        {{ t(showPassword ? 'portal.server.hide' : 'portal.server.show') }}
                    </button>
                    <button
                        type="button"
                        class="act shrink-0 !text-[13px] !text-primary"
                        @click="copy(server.password)">
                        {{ t('portal.server.copy') }}
                    </button>
                </div>
                <div class="flex items-center gap-3">
                    <dt class="w-20 shrink-0 text-base-content/55">
                        {{ t(server.hourly_cents === null ? 'portal.server.expires' : 'portal.hourly.until') }}
                    </dt>
                    <dd class="font-medium whitespace-nowrap" :class="expired && 'text-error'">
                        {{ server.expires_at === null ? t('portal.sub.forever') : formatDay(server.expires_at) }}
                        <span v-if="server.hourly_cents !== null && server.expires_at !== null" class="num">
                            {{ formatClock(server.expires_at) }}
                        </span>
                    </dd>
                    <span v-if="server.hourly_cents !== null" class="num ml-auto text-[13px] text-base-content/70">
                        {{ formatPrice(server.hourly_cents, server.currency) }} / {{ t('portal.hourly.per') }}
                    </span>
                    <label
                        v-else-if="server.expires_at !== null && server.status !== 'deleting'"
                        class="ml-auto flex cursor-pointer items-center gap-2 text-right text-[13px] text-base-content/70">
                        {{ t('portal.server.autoRenew') }}
                        <Switch
                            size="xs"
                            :model-value="server.auto_renew"
                            :disabled="sending"
                            :label="t('portal.server.autoRenew')"
                            @update:model-value="emit('command', 'autoRenew')" />
                    </label>
                </div>
                <div v-if="server.running" class="flex items-center gap-3">
                    <dt class="w-20 shrink-0 text-base-content/55">{{ t('portal.server.uptime') }}</dt>
                    <dd class="num font-medium">{{ formatUptime(server.uptime_secs) }}</dd>
                </div>
            </dl>
            <div class="flex flex-col justify-center gap-4 border-t border-base-300/60 px-6 py-5 md:border-t-0">
                <UsageBar
                    :label="t('portal.server.cpu')"
                    :detail="t('server.cores', { n: server.cores })"
                    :pct="server.running && server.cpu !== null ? server.cpu * 100 : null" />
                <UsageBar
                    :label="t('portal.server.memory')"
                    :detail="memoryText(server.memory_mb)"
                    :pct="server.running ? share(server.memory_used, server.memory_mb * 1024 ** 2) : null" />
                <UsageBar
                    :label="t('portal.server.trafficUsed')"
                    :detail="trafficText"
                    :pct="share(server.traffic_used, (trafficLimit(server) ?? 0) * 1024 ** 3)" />
                <UsageBar
                    v-for="f in partitions"
                    :key="f.mount"
                    :label="t('server.diskUsed', { mount: f.mount })"
                    :detail="`${formatBytes(f.used)} / ${formatBytes(f.total)}`"
                    :pct="share(f.used, f.total)" />
                <div class="flex items-baseline gap-2 text-[13px]">
                    <span class="font-medium text-base-content/85">{{ t('portal.server.disk') }}</span>
                    <span class="num text-base-content/60">
                        {{ [server.disk_gb, ...server.disks.map((d) => d.gb)].map(diskText).join(' + ') }}
                    </span>
                    <span class="ml-auto font-medium text-base-content/85">{{ t('portal.server.rate') }}</span>
                    <span class="num text-base-content/60">
                        {{ server.rate_mbps ? `${server.rate_mbps} Mbps` : t('common.unlimited') }}
                    </span>
                </div>
            </div>
        </div>
    </li>
</template>
