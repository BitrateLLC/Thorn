<script setup lang="ts">
import { computed, ref } from 'vue'
import { useToast } from '../../composables/useToast'
import type { ClientTargetInfo, PortalSubscriptionView } from '../../shared/api/models'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'
import { useI18n } from '../../i18n'
import { errorText, serverText } from '../../i18n/server'
import { formatBytes } from '../../shared/utils/format'
import RegionFlag from '../machines/RegionFlag.vue'
import Segmented from '../ui/Segmented.vue'

const props = defineProps<{ view: PortalSubscriptionView | null }>()
const emit = defineEmits<{
    (e: 'browsePlans'): void
    (e: 'changed'): void
}>()

const { pushToast } = useToast()
const { t, tn, locale } = useI18n()

const sub = computed(() => props.view?.subscription ?? null)
const copyMode = ref<'full' | 'provider'>('full')
const resetting = ref(false)

const KNOWN_STATUS = ['active', 'expired', 'quota_exceeded', 'suspended']
/** 说明里用反引号包住的部分按代码显示 */
const GUIDES = [
    { name: 'Mihomo', text: 'portal.link.guideMihomo' },
    { name: 'Surge', text: 'portal.link.guideSurge' },
    { name: 'sing-box', text: 'portal.link.guideSingbox' },
]
const statusLabel = computed(() => {
    const s = sub.value
    if (!s) return ''
    if (s.effective_active) return t('portal.sub.active')
    // 状态仍是 active 却不可用，说明是到期或流量用完
    if (s.status === 'active') {
        const expired = s.expires_at !== null && s.expires_at * 1000 <= Date.now()
        return t(expired ? 'portal.sub.expired' : 'portal.sub.quota_exceeded')
    }
    return KNOWN_STATUS.includes(s.status) ? t(`portal.sub.${s.status}`) : s.status
})

const used = computed(() => (sub.value ? sub.value.used_up + sub.value.used_down : 0))
const usedPct = computed(() => {
    const limit = sub.value?.traffic_limit_bytes
    return limit ? Math.min(100, (used.value / limit) * 100) : null
})
const barClass = computed(() => {
    const v = usedPct.value ?? 0
    return v >= 90 ? 'bg-error' : v >= 75 ? 'bg-warning' : 'bg-primary'
})

const expiry = computed(() => {
    const at = sub.value?.expires_at
    if (!at) return { main: t('portal.sub.forever'), hint: '' }
    const days = Math.ceil((at - Date.now() / 1000) / 86400)
    return {
        main: new Date(at * 1000).toLocaleDateString(locale.value === 'zh' ? 'zh-CN' : 'en-US', {
            year: 'numeric',
            month: locale.value === 'zh' ? 'numeric' : 'short',
            day: 'numeric',
        }),
        hint: days > 0 ? tn('portal.sub.daysLeft', days) : t('portal.sub.expired'),
    }
})

const subPath = computed(() => {
    const base = props.view?.sub_path
    if (!base) return null
    return copyMode.value === 'provider' ? `${base}?mode=provider` : base
})

/** Snell v6 只有较新的内核认识，旧客户端拉到的订阅里不会有这些线路 */
const hasSnellV6 = computed(() => props.view?.endpoints.some((e) => e.exit_protocol === 'snell-v6') ?? false)

function fullUrl(path: string): string {
    return `${window.location.origin}${path}`
}

async function copyUrl(path: string, label: string) {
    try {
        await navigator.clipboard.writeText(fullUrl(path))
        pushToast('success', t('portal.link.copied', { name: label }))
    } catch {
        pushToast('error', t('portal.link.copyFailed'))
    }
}

function clientCopyPath(client: ClientTargetInfo): string {
    return copyMode.value === 'provider' && client.provider_path ? client.provider_path : client.path
}

function clientCopyLabel(client: ClientTargetInfo): string {
    return copyMode.value === 'provider' && client.provider_path
        ? `${serverText(client.label)} Provider`
        : serverText(client.label)
}

async function handleResetToken(rotateCreds: boolean) {
    const msg = t(rotateCreds ? 'portal.link.resetAllConfirm' : 'portal.link.resetConfirm')
    if (!window.confirm(msg)) return
    resetting.value = true
    try {
        await subscriptionApi.resetMyToken(rotateCreds)
        pushToast('success', t(rotateCreds ? 'portal.link.resetAllDone' : 'portal.link.resetDone'))
        emit('changed')
    } catch (err) {
        pushToast('error', errorText(err))
    } finally {
        resetting.value = false
    }
}
</script>

<template>
    <!-- 未订阅 -->
    <section v-if="!sub || !view" class="portal-card flex flex-col items-center px-6 py-20 text-center">
        <span class="flex h-14 w-14 items-center justify-center rounded-2xl bg-primary/10 text-primary">
            <svg
                viewBox="0 0 24 24"
                class="h-7 w-7"
                fill="none"
                stroke="currentColor"
                stroke-width="1.6"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true">
                <path d="M4.5 8.5 12 4l7.5 4.5v7L12 20l-7.5-4.5z" />
                <path d="M12 12v8M4.5 8.5 12 12l7.5-3.5" />
            </svg>
        </span>
        <h2 class="mt-5 text-[18px] font-semibold">{{ t('portal.sub.empty') }}</h2>
        <p class="mt-2 text-[14.5px] text-base-content/60">{{ t('portal.sub.emptyHint') }}</p>
        <button type="button" class="portal-btn-primary mt-6" @click="emit('browsePlans')">
            {{ t('portal.title.plans') }}
        </button>
    </section>

    <div v-else class="flex flex-col gap-5">
        <!-- 套餐用量 -->
        <section class="portal-card p-6">
            <div class="flex flex-wrap items-center gap-x-3 gap-y-2">
                <h2 class="text-[20px] font-semibold tracking-tight">{{ sub.plan_name ?? t('portal.sub.noPlan') }}</h2>
                <span
                    class="rounded-full px-2.5 py-0.5 text-[12.5px] font-medium"
                    :class="sub.effective_active ? 'bg-success/10 text-success' : 'bg-error/10 text-error'">
                    {{ statusLabel }}
                </span>
                <button type="button" class="portal-btn-ghost -mr-3 ml-auto" @click="emit('browsePlans')">
                    {{ t('portal.sub.renew') }}
                </button>
            </div>

            <div class="mt-6 grid grid-cols-1 gap-x-10 gap-y-5 sm:grid-cols-[minmax(0,1fr)_auto_auto]">
                <div class="min-w-0">
                    <div class="text-[13px] text-base-content/60">{{ t('portal.sub.used') }}</div>
                    <div class="num mt-1 text-[18px] font-semibold">
                        {{ formatBytes(used) }}
                        <span class="text-[14px] font-normal text-base-content/55">
                            /
                            {{ sub.traffic_limit_bytes ? formatBytes(sub.traffic_limit_bytes) : t('common.unlimited') }}
                        </span>
                    </div>
                    <div v-if="usedPct !== null" class="mt-2.5 h-1.5 overflow-hidden rounded-full bg-base-content/8">
                        <div class="h-full rounded-full" :class="barClass" :style="{ width: `${usedPct}%` }" />
                    </div>
                </div>
                <div>
                    <div class="text-[13px] text-base-content/60">{{ t('portal.sub.expires') }}</div>
                    <div class="num mt-1 text-[18px] font-semibold">{{ expiry.main }}</div>
                    <div v-if="expiry.hint" class="num mt-0.5 text-[13px] text-base-content/55">{{ expiry.hint }}</div>
                </div>
                <div>
                    <div class="text-[13px] text-base-content/60">{{ t('portal.sub.devices') }}</div>
                    <div class="num mt-1 text-[18px] font-semibold">
                        {{
                            sub.device_limit
                                ? t('portal.sub.deviceCount', { n: sub.device_limit })
                                : t('common.unlimited')
                        }}
                    </div>
                </div>
            </div>
        </section>

        <!-- 订阅链接 -->
        <section v-if="subPath" class="portal-card">
            <div class="portal-card-head">
                <h2 class="portal-card-title">{{ t('portal.link.title') }}</h2>
                <Segmented
                    v-model="copyMode"
                    size="md"
                    :label="t('portal.link.format')"
                    :options="[
                        { value: 'full', label: t('portal.link.full') },
                        { value: 'provider', label: t('portal.link.provider') },
                    ]" />
            </div>
            <div class="flex flex-col gap-4 px-6 py-5">
                <div
                    class="flex items-center gap-2 rounded-xl border border-base-300 bg-base-200/50 py-1.5 pr-1.5 pl-4">
                    <code class="num min-w-0 flex-1 truncate text-[14px] text-base-content/85">
                        {{ fullUrl(subPath) }}
                    </code>
                    <button
                        type="button"
                        class="h-9 shrink-0 rounded-lg bg-primary px-4 text-[14px] font-medium text-primary-content transition-opacity hover:opacity-90"
                        @click="
                            copyUrl(
                                subPath,
                                copyMode === 'provider' ? `${t('portal.link.auto')} Provider` : t('portal.link.auto'),
                            )
                        ">
                        {{ t('common.copy') }}
                    </button>
                </div>
                <p class="-mt-1 text-[13.5px] leading-relaxed text-base-content/60">
                    {{ t(copyMode === 'provider' ? 'portal.link.providerHint' : 'portal.link.fullHint') }}
                </p>

                <div class="flex flex-col gap-2.5">
                    <span class="portal-label">{{ t('portal.link.byClient') }}</span>
                    <div class="grid grid-cols-2 gap-2.5 sm:grid-cols-3">
                        <button
                            v-for="client in view.clients"
                            :key="client.target"
                            type="button"
                            class="group flex items-center justify-between gap-2 rounded-xl border border-base-300 bg-base-100 px-3.5 py-3 text-left transition-colors hover:border-primary/40 hover:bg-primary/[0.03]"
                            @click="copyUrl(clientCopyPath(client), clientCopyLabel(client))">
                            <span class="min-w-0">
                                <span class="block text-[14px] leading-snug font-medium">
                                    {{ serverText(client.label) }}
                                </span>
                                <span class="mt-0.5 block text-[12px] text-base-content/50">
                                    {{
                                        copyMode === 'provider' && client.provider_path
                                            ? t('portal.link.kindProvider')
                                            : client.supports_chain
                                              ? t('portal.link.kindChain')
                                              : t('portal.link.kindPlain')
                                    }}
                                </span>
                            </span>
                            <svg
                                viewBox="0 0 24 24"
                                class="h-4 w-4 shrink-0 text-base-content/30 transition-colors group-hover:text-primary"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="1.8"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true">
                                <path d="M9 9h10.5v10.5H9zM4.5 15V4.5H15" />
                            </svg>
                        </button>
                    </div>
                </div>

                <details
                    v-if="copyMode === 'provider'"
                    class="group rounded-xl border border-base-300 bg-base-200/40 px-4 py-3">
                    <summary class="cursor-pointer text-[13px] font-medium text-base-content/75 select-none">
                        {{ t('portal.link.guide') }}
                    </summary>
                    <div class="mt-2.5 flex flex-col gap-2 text-[12.5px] leading-relaxed text-base-content/70">
                        <p v-for="g in GUIDES" :key="g.name">
                            <strong class="mr-1 text-base-content/90">{{ g.name }}</strong>
                            <template v-for="(part, i) in t(g.text).split('`')" :key="i">
                                <code v-if="i % 2" class="num">{{ part }}</code>
                                <template v-else>{{ part }}</template>
                            </template>
                        </p>
                    </div>
                </details>

                <div
                    class="flex flex-wrap items-center gap-x-1 gap-y-1 border-t border-base-300/60 pt-4 text-[13.5px] text-base-content/60">
                    <span class="mr-auto">{{ t('portal.link.resetHint') }}</span>
                    <button
                        type="button"
                        class="portal-btn-ghost"
                        :disabled="resetting"
                        @click="handleResetToken(false)">
                        {{ t('portal.link.reset') }}
                    </button>
                    <button
                        type="button"
                        class="portal-btn-ghost !text-error hover:!bg-error/10"
                        :disabled="resetting"
                        @click="handleResetToken(true)">
                        {{ t('portal.link.resetAll') }}
                    </button>
                </div>
            </div>
        </section>

        <!-- 可用线路 -->
        <section class="portal-card">
            <div class="portal-card-head">
                <h2 class="portal-card-title">
                    {{ t('portal.route.title') }}
                    <span class="num ml-1 text-[15px] font-normal text-base-content/50">
                        {{ view.endpoints.length }}
                    </span>
                </h2>
            </div>
            <p v-if="view.endpoints.length === 0" class="px-6 py-10 text-center text-[14px] text-base-content/60">
                {{ t('portal.route.empty') }}
            </p>
            <p v-if="hasSnellV6" class="px-6 pt-4 text-[13.5px] leading-relaxed text-base-content/60">
                {{ t('portal.route.snellV6') }}
            </p>
            <ul v-if="view.endpoints.length > 0" class="grid grid-cols-1 gap-x-10 px-6 py-2 sm:grid-cols-2">
                <li
                    v-for="ep in view.endpoints"
                    :key="ep.id"
                    class="flex items-center gap-3 border-b border-base-300/50 py-3.5">
                    <RegionFlag :code="ep.exit_region" />
                    <div class="min-w-0 flex-1">
                        <div class="truncate text-[14.5px] font-medium" :title="ep.name">{{ ep.name }}</div>
                        <div class="num mt-0.5 text-[13px] text-base-content/55">
                            {{ ep.exit_protocol ?? '-' }} ·
                            {{
                                ep.mode === 'chain'
                                    ? t('portal.route.chain', { n: ep.hop_count })
                                    : ep.mode === 'forward'
                                      ? t('portal.route.forward')
                                      : t('portal.route.direct')
                            }}
                            <template v-if="ep.rate_multiplier !== 1">
                                · {{ t('portal.route.rate', { n: ep.rate_multiplier }) }}
                            </template>
                        </div>
                    </div>
                    <span
                        class="flex shrink-0 items-center gap-1.5 text-[13px]"
                        :class="ep.online ? 'text-success' : 'text-base-content/50'">
                        <span class="dot" :class="ep.online ? 'dot-live' : ''" />
                        {{ t(ep.online ? 'portal.route.online' : 'portal.route.offline') }}
                    </span>
                </li>
            </ul>
        </section>
    </div>
</template>
