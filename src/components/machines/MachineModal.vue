<script setup lang="ts">
import { ref, watch } from 'vue'
import type { MachineView } from '../../shared/api/models'
import { randomSecret } from '../../shared/utils/format'
import ModalShell from '../layout/ModalShell.vue'

const REGION_PRESETS = ['HK', 'JP', 'SG', 'US', 'TW', 'KR', 'DE', 'GB', 'FR', 'NL', 'CA', 'AU', 'CN', 'IN', 'RU', 'BR']
const GIB = 1024 * 1024 * 1024

const props = defineProps<{
    open: boolean
    editing: MachineView | null
    saving: boolean
}>()

const emit = defineEmits<{
    (e: 'close'): void
    (
        e: 'save',
        payload: {
            machine_id: string
            name: string
            token?: string
            remark: string
            region?: string | null
            public_host?: string | null
            traffic_limit_bytes?: number | null
            expires_at?: number | null
        },
    ): void
}>()

const machineId = ref('')
const name = ref('')
const token = ref('')
const region = ref('')
const publicHost = ref('')
const trafficLimitGb = ref<string | number>('')
const expiresDate = ref('')
const remark = ref('')
const error = ref('')

// Track whether user actually modified quota or expiry so remark-only edits preserve exact bytes & timestamps.
const limitDirty = ref(false)
const expiresDirty = ref(false)

function unixToDateInput(ts: number | null | undefined): string {
    if (!ts) return ''
    const d = new Date(ts * 1000)
    if (Number.isNaN(d.getTime())) return ''
    const y = d.getFullYear()
    const m = String(d.getMonth() + 1).padStart(2, '0')
    const day = String(d.getDate()).padStart(2, '0')
    return `${y}-${m}-${day}`
}

function dateInputToUnix(dateStr: string): number | null {
    const trimmed = dateStr.trim()
    if (!trimmed) return null
    const parts = trimmed.split('-').map(Number)
    if (parts.length !== 3 || parts.some((n) => !Number.isInteger(n))) return null
    const [year, month, day] = parts
    if (year < 1970 || year > 9999 || month < 1 || month > 12 || day < 1 || day > 31) return null
    const d = new Date(year, month - 1, day, 23, 59, 59)
    if (d.getFullYear() !== year || d.getMonth() !== month - 1 || d.getDate() !== day) return null
    const sec = Math.floor(d.getTime() / 1000)
    return sec > 0 ? sec : null
}

function formatGiBDisplay(bytes: number): string {
    const gib = bytes / GIB
    // Preserve up to 6 decimals without trailing zeros so sub-GiB quotas (e.g. 1 MiB) never round to 0.
    return Number(gib.toFixed(6)).toString()
}

watch(
    () => [props.open, props.editing] as const,
    ([isOpen, item]) => {
        if (!isOpen) return
        error.value = ''
        limitDirty.value = false
        expiresDirty.value = false
        if (item) {
            machineId.value = item.machine_id
            name.value = item.name
            token.value = ''
            region.value = item.region ?? ''
            publicHost.value = item.public_host ?? ''
            trafficLimitGb.value = item.traffic_limit_bytes ? formatGiBDisplay(item.traffic_limit_bytes) : ''
            expiresDate.value = unixToDateInput(item.expires_at)
            remark.value = item.remark
        } else {
            machineId.value = ''
            name.value = ''
            token.value = `thorn_${randomSecret(32)}`
            region.value = ''
            publicHost.value = ''
            trafficLimitGb.value = ''
            expiresDate.value = ''
            remark.value = ''
        }
    },
    { immediate: true },
)

function regenerateToken() {
    token.value = `thorn_${randomSecret(32)}`
}

function submit() {
    error.value = ''
    if (!machineId.value.trim()) {
        error.value = '请输入 Machine ID（例如 hk-01）'
        return
    }
    if (!name.value.trim()) {
        error.value = '请输入机器显示名称'
        return
    }

    let limitBytes: number | null = props.editing?.traffic_limit_bytes ?? null
    if (!props.editing || limitDirty.value) {
        limitBytes = null
        const rawLimit = String(trafficLimitGb.value ?? '').trim()
        if (rawLimit !== '') {
            const gb = Number(rawLimit)
            if (!Number.isFinite(gb) || gb < 0) {
                error.value = '流量上限必须为非负数字（GiB）'
                return
            }
            if (gb > 0) {
                const bytes = Math.round(gb * GIB)
                if (!Number.isSafeInteger(bytes) || bytes > Number.MAX_SAFE_INTEGER) {
                    error.value = '流量上限超出允许范围'
                    return
                }
                limitBytes = bytes
            }
        }
    }

    const regionVal = region.value.trim().toUpperCase() || null
    if (regionVal && !/^[A-Z0-9-]{1,8}$/.test(regionVal)) {
        error.value = '地区码仅支持 1~8 位字母、数字或连字符（如 HK、US）'
        return
    }

    let expiresUnix: number | null = props.editing?.expires_at ?? null
    if (!props.editing || expiresDirty.value) {
        const rawExpires = expiresDate.value.trim()
        expiresUnix = dateInputToUnix(rawExpires)
        if (rawExpires !== '' && expiresUnix === null) {
            error.value = '请输入有效的到期日期（1970 年及之后）'
            return
        }
    }

    emit('save', {
        machine_id: machineId.value.trim(),
        name: name.value.trim(),
        // Never submit token on profile edit — token rotation is isolated to the dedicated rotate-token action.
        token: props.editing ? undefined : token.value.trim() || undefined,
        remark: remark.value.trim(),
        region: regionVal,
        public_host: publicHost.value.trim() || null,
        traffic_limit_bytes: limitBytes,
        expires_at: expiresUnix,
    })
}
</script>

<template>
    <ModalShell
        :open="open"
        :title="editing ? '编辑 Agent 机器' : '添加 Rose Agent 机器'"
        subtitle="机器 ID 与 Token 会写入 agent.json，供 Rose 建立长连接"
        width="max-w-xl"
        @close="emit('close')">
        <div v-if="error" class="mb-3 flex items-start gap-2 rounded-lg bg-error/10 px-3 py-2 text-[11.5px] text-error">
            <span class="dot dot-error mt-1.5" />
            {{ error }}
        </div>

        <form id="machine-form" class="flex flex-col gap-3.5" @submit.prevent="submit">
            <div>
                <label class="field-label" for="machine-id">Machine ID</label>
                <input
                    id="machine-id"
                    v-model="machineId"
                    type="text"
                    class="input input-sm num w-full"
                    placeholder="hk-01"
                    :disabled="Boolean(editing)"
                    required />
                <p class="sub mt-1">
                    对应 Agent 请求头
                    <code class="num text-base-content/60">X-Rose-Machine-Id</code>
                    ，创建后不可修改。
                </p>
            </div>

            <div>
                <label class="field-label" for="machine-name">显示名称</label>
                <input
                    id="machine-name"
                    v-model="name"
                    type="text"
                    class="input input-sm w-full"
                    placeholder="香港 BGP-01"
                    required />
            </div>

            <div v-if="!editing">
                <label class="field-label" for="machine-token">认证 Token</label>
                <div class="flex gap-1.5">
                    <input
                        id="machine-token"
                        v-model="token"
                        type="text"
                        class="input input-sm num w-full text-[11px]"
                        placeholder="留空则由后端自动生成" />
                    <button
                        type="button"
                        class="btn btn-sm h-8 min-h-8 shrink-0 px-2.5 text-[12px] font-normal"
                        @click="regenerateToken">
                        重新生成
                    </button>
                </div>
            </div>
            <div v-else class="rounded-lg bg-base-200/50 px-3 py-2 text-[11.5px] text-base-content/65">
                认证 Token 已与普通资料解耦；如需更换凭据，请在「接入配置」中点击「轮换
                Token」（轮换后旧连接将立即下线）。
            </div>

            <div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <div>
                    <label class="field-label" for="machine-region">地区码</label>
                    <input
                        id="machine-region"
                        v-model="region"
                        type="text"
                        list="machine-region-presets"
                        maxlength="8"
                        class="input input-sm num w-full uppercase"
                        placeholder="HK / JP / SG" />
                    <datalist id="machine-region-presets">
                        <option v-for="code in REGION_PRESETS" :key="code" :value="code" />
                    </datalist>
                </div>

                <div>
                    <label class="field-label" for="machine-traffic-limit">累计流量上限 (GiB)</label>
                    <input
                        id="machine-traffic-limit"
                        v-model="trafficLimitGb"
                        type="number"
                        min="0"
                        step="any"
                        class="input input-sm num w-full"
                        placeholder="留空不限"
                        @input="limitDirty = true"
                        @change="limitDirty = true" />
                </div>

                <div>
                    <label class="field-label" for="machine-expires">到期日期</label>
                    <input
                        id="machine-expires"
                        v-model="expiresDate"
                        type="date"
                        class="input input-sm num w-full"
                        @input="expiresDirty = true"
                        @change="expiresDirty = true" />
                </div>
            </div>

            <div>
                <label class="field-label" for="machine-public-host">客户端连接域名 / 公网 IP（用于订阅生成）</label>
                <input
                    id="machine-public-host"
                    v-model="publicHost"
                    type="text"
                    class="input input-sm num w-full"
                    placeholder="如 hk1.example.com（留空则自动使用探针上报的公网 IPv4 / IPv6）" />
            </div>

            <div>
                <label class="field-label" for="machine-remark">备注</label>
                <input
                    id="machine-remark"
                    v-model="remark"
                    type="text"
                    class="input input-sm w-full"
                    placeholder="机房 / 线路 / 计费方式，可留空" />
            </div>
        </form>

        <template #footer>
            <button class="btn btn-ghost btn-sm h-8 min-h-8 px-3 text-[12px] font-normal" @click="emit('close')">
                取消
            </button>
            <button
                type="submit"
                form="machine-form"
                class="btn btn-primary btn-sm h-8 min-h-8 px-3.5 text-[12px]"
                :disabled="saving">
                <span v-if="saving" class="loading loading-spinner loading-xs" />
                {{ editing ? '保存修改' : '创建机器' }}
            </button>
        </template>
    </ModalShell>
</template>
