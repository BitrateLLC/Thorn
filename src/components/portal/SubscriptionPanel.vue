<script setup lang="ts">
import { computed, ref } from 'vue'
import { useToast } from '../../composables/useToast'
import type { ClientTargetInfo, PortalSubscriptionView } from '../../shared/api/models'
import { subscriptionApi } from '../../shared/api/modules/subscriptions'
import { formatBytes } from '../../shared/utils/format'
import RegionFlag from '../machines/RegionFlag.vue'
import Segmented from '../ui/Segmented.vue'

const props = defineProps<{ view: PortalSubscriptionView | null }>()
const emit = defineEmits<{
    (e: 'browsePlans'): void
    (e: 'changed'): void
}>()

const { pushToast } = useToast()

const sub = computed(() => props.view?.subscription ?? null)
const copyMode = ref<'full' | 'provider'>('full')
const resetting = ref(false)

const STATUS_LABEL: Record<string, string> = {
    active: '正常',
    expired: '已过期',
    quota_exceeded: '流量已用完',
    suspended: '已暂停',
}
const statusLabel = computed(() => {
    const s = sub.value
    if (!s) return ''
    if (s.effective_active) return '正常'
    // 状态仍是 active 却不可用，说明是到期或流量用完
    if (s.status === 'active') {
        const expired = s.expires_at !== null && s.expires_at * 1000 <= Date.now()
        return STATUS_LABEL[expired ? 'expired' : 'quota_exceeded']
    }
    return STATUS_LABEL[s.status] ?? s.status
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
    if (!at) return { main: '永久有效', hint: '' }
    const days = Math.ceil((at - Date.now() / 1000) / 86400)
    return {
        main: new Date(at * 1000).toLocaleDateString('zh-CN'),
        hint: days > 0 ? `还剩 ${days} 天` : '已过期',
    }
})

const subPath = computed(() => {
    const base = props.view?.sub_path
    if (!base) return null
    return copyMode.value === 'provider' ? `${base}?mode=provider` : base
})

function fullUrl(path: string): string {
    return `${window.location.origin}${path}`
}

async function copyUrl(path: string, label: string) {
    try {
        await navigator.clipboard.writeText(fullUrl(path))
        pushToast('success', `已复制 ${label} 订阅链接`)
    } catch {
        pushToast('error', '复制失败，请检查浏览器剪贴板权限')
    }
}

function clientCopyPath(client: ClientTargetInfo): string {
    return copyMode.value === 'provider' && client.provider_path ? client.provider_path : client.path
}

function clientCopyLabel(client: ClientTargetInfo): string {
    return copyMode.value === 'provider' && client.provider_path ? `${client.label} Provider` : client.label
}

async function handleResetToken(rotateCreds: boolean) {
    const msg = rotateCreds
        ? '确定重置订阅链接并更换全部节点连接密钥？重置后需在代理软件中重新拉取订阅。'
        : '确定重置订阅链接？旧链接将立即失效。'
    if (!window.confirm(msg)) return
    resetting.value = true
    try {
        await subscriptionApi.resetMyToken(rotateCreds)
        pushToast('success', rotateCreds ? '已重置订阅链接与代理密钥' : '已重置订阅链接')
        emit('changed')
    } catch (err) {
        pushToast('error', err instanceof Error ? err.message : String(err))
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
        <h2 class="mt-5 text-[18px] font-semibold">还没有开通订阅</h2>
        <p class="mt-2 text-[14.5px] text-base-content/60">选好套餐后，订阅链接和可用线路会出现在这里。</p>
        <button type="button" class="portal-btn-primary mt-6" @click="emit('browsePlans')">选购套餐</button>
    </section>

    <div v-else class="flex flex-col gap-5">
        <!-- 套餐用量 -->
        <section class="portal-card p-6">
            <div class="flex flex-wrap items-center gap-x-3 gap-y-2">
                <h2 class="text-[20px] font-semibold tracking-tight">{{ sub.plan_name ?? '未关联套餐' }}</h2>
                <span
                    class="rounded-full px-2.5 py-0.5 text-[12.5px] font-medium"
                    :class="sub.effective_active ? 'bg-success/10 text-success' : 'bg-error/10 text-error'">
                    {{ statusLabel }}
                </span>
                <button type="button" class="portal-btn-ghost -mr-3 ml-auto" @click="emit('browsePlans')">
                    续费或更换
                </button>
            </div>

            <div class="mt-6 grid grid-cols-1 gap-x-10 gap-y-5 sm:grid-cols-[minmax(0,1fr)_auto_auto]">
                <div class="min-w-0">
                    <div class="text-[13px] text-base-content/60">已用流量</div>
                    <div class="num mt-1 text-[18px] font-semibold">
                        {{ formatBytes(used) }}
                        <span class="text-[14px] font-normal text-base-content/55">
                            / {{ sub.traffic_limit_bytes ? formatBytes(sub.traffic_limit_bytes) : '不限' }}
                        </span>
                    </div>
                    <div v-if="usedPct !== null" class="mt-2.5 h-1.5 overflow-hidden rounded-full bg-base-content/8">
                        <div class="h-full rounded-full" :class="barClass" :style="{ width: `${usedPct}%` }" />
                    </div>
                </div>
                <div>
                    <div class="text-[13px] text-base-content/60">到期时间</div>
                    <div class="num mt-1 text-[18px] font-semibold">{{ expiry.main }}</div>
                    <div v-if="expiry.hint" class="num mt-0.5 text-[13px] text-base-content/55">{{ expiry.hint }}</div>
                </div>
                <div>
                    <div class="text-[13px] text-base-content/60">同时在线设备</div>
                    <div class="num mt-1 text-[18px] font-semibold">
                        {{ sub.device_limit ? `${sub.device_limit} 台` : '不限' }}
                    </div>
                </div>
            </div>
        </section>

        <!-- 订阅链接 -->
        <section v-if="subPath" class="portal-card">
            <div class="portal-card-head">
                <h2 class="portal-card-title">订阅链接</h2>
                <Segmented
                    v-model="copyMode"
                    size="md"
                    label="订阅格式"
                    :options="[
                        { value: 'full', label: '完整配置' },
                        { value: 'provider', label: '纯节点' },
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
                        @click="copyUrl(subPath, copyMode === 'provider' ? '自动识别 Provider' : '自动识别')">
                        复制
                    </button>
                </div>
                <p class="-mt-1 text-[13.5px] leading-relaxed text-base-content/60">
                    {{
                        copyMode === 'provider'
                            ? '只提供节点列表，规则与策略组由你自己维护。'
                            : '自带规则与策略组，导入即用；会根据客户端自动适配格式。自动识别不准时，请用下面对应客户端的链接。'
                    }}
                </p>

                <div class="flex flex-col gap-2.5">
                    <span class="portal-label">按客户端导入</span>
                    <div class="grid grid-cols-2 gap-2.5 sm:grid-cols-3">
                        <button
                            v-for="client in view.clients"
                            :key="client.target"
                            type="button"
                            class="group flex items-center justify-between gap-2 rounded-xl border border-base-300 bg-base-100 px-3.5 py-3 text-left transition-colors hover:border-primary/40 hover:bg-primary/[0.03]"
                            @click="copyUrl(clientCopyPath(client), clientCopyLabel(client))">
                            <span class="min-w-0">
                                <span class="block text-[14px] leading-snug font-medium">
                                    {{ client.label }}
                                </span>
                                <span class="mt-0.5 block text-[12px] text-base-content/50">
                                    {{
                                        copyMode === 'provider' && client.provider_path
                                            ? 'Provider 格式'
                                            : client.supports_chain
                                              ? '支持链式 Relay'
                                              : '标准订阅'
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
                        各客户端 Provider 接入说明
                    </summary>
                    <div class="mt-2.5 flex flex-col gap-2 text-[12.5px] leading-relaxed text-base-content/70">
                        <p>
                            <strong class="text-base-content/90">Mihomo：</strong>
                            填入
                            <code class="num">proxy-providers</code>
                            ；如需隐藏中转跳，把
                            <code class="num">exclude-filter: '^\[中转\]'</code>
                            写在
                            <code class="num">proxy-groups</code>
                            上（不要写在 provider 上）。
                        </p>
                        <p>
                            <strong class="text-base-content/90">Surge：</strong>
                            填入
                            <code class="num">policy-path=</code>
                            ；含链式 Relay 时不要在同一策略组用
                            <code class="num">policy-regex-filter</code>
                            过滤中转。
                        </p>
                        <p>
                            <strong class="text-base-content/90">sing-box：</strong>
                            仅输出
                            <code class="num">{"outbounds":[...]}</code>
                            片段，官方客户端请改用完整配置。
                        </p>
                    </div>
                </details>

                <div
                    class="flex flex-wrap items-center gap-x-1 gap-y-1 border-t border-base-300/60 pt-4 text-[13.5px] text-base-content/60">
                    <span class="mr-auto">链接泄露时可以重置，旧链接会立即失效。</span>
                    <button
                        type="button"
                        class="portal-btn-ghost"
                        :disabled="resetting"
                        @click="handleResetToken(false)">
                        重置链接
                    </button>
                    <button
                        type="button"
                        class="portal-btn-ghost !text-error hover:!bg-error/10"
                        :disabled="resetting"
                        @click="handleResetToken(true)">
                        重置链接与密钥
                    </button>
                </div>
            </div>
        </section>

        <!-- 可用线路 -->
        <section class="portal-card">
            <div class="portal-card-head">
                <h2 class="portal-card-title">
                    可用线路
                    <span class="num ml-1 text-[15px] font-normal text-base-content/50">
                        {{ view.endpoints.length }}
                    </span>
                </h2>
            </div>
            <p v-if="view.endpoints.length === 0" class="px-6 py-10 text-center text-[14px] text-base-content/60">
                当前套餐还没有可用线路，请联系管理员。
            </p>
            <ul v-else class="grid grid-cols-1 gap-x-10 px-6 py-2 sm:grid-cols-2">
                <li
                    v-for="ep in view.endpoints"
                    :key="ep.id"
                    class="flex items-center gap-3 border-b border-base-300/50 py-3.5">
                    <RegionFlag :code="ep.exit_region" />
                    <div class="min-w-0 flex-1">
                        <div class="truncate text-[14.5px] font-medium" :title="ep.name">{{ ep.name }}</div>
                        <div class="num mt-0.5 text-[13px] text-base-content/55">
                            {{ ep.exit_protocol ?? '-' }} ·
                            {{ ep.mode === 'chain' ? `${ep.hop_count} 跳中转` : '直连' }}
                            <template v-if="ep.rate_multiplier !== 1">· {{ ep.rate_multiplier }} 倍流量</template>
                        </div>
                    </div>
                    <span
                        class="flex shrink-0 items-center gap-1.5 text-[13px]"
                        :class="ep.online ? 'text-success' : 'text-base-content/50'">
                        <span class="dot" :class="ep.online ? 'dot-live' : ''" />
                        {{ ep.online ? '在线' : '离线' }}
                    </span>
                </li>
            </ul>
        </section>
    </div>
</template>
