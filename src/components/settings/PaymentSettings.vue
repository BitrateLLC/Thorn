<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useToast } from '../../composables/useToast'
import type {
    PaymentChannelReq,
    PaymentChannelView,
    PaymentFieldSpec,
    PaymentGatewayMeta,
    PaymentSettingsView,
} from '../../shared/api/models'
import { systemApi } from '../../shared/api/modules/system'
import ModalShell from '../layout/ModalShell.vue'
import Select from '../ui/Select.vue'
import Switch from '../ui/Switch.vue'

/**
 * 支付设置：站点地址 + 支付渠道列表。
 * 渠道的增删改、启停和排序立即保存；站点地址随页面顶部的「保存设置」一起保存（见 save）。
 */
defineProps<{ canUpdate: boolean }>()

const { pushToast } = useToast()

const loaded = ref(false)
const publicUrl = ref('')
const savedPublicUrl = ref('')
const channels = ref<PaymentChannelView[]>([])
const gateways = ref<PaymentGatewayMeta[]>([])

const gatewayOf = (kind: string) => gateways.value.find((g) => g.kind === kind)

function errorText(err: unknown) {
    return err instanceof Error ? err.message : String(err)
}

function apply(view: PaymentSettingsView) {
    publicUrl.value = view.public_url
    savedPublicUrl.value = view.public_url
    channels.value = view.channels
    gateways.value = view.gateways
    loaded.value = true
}

onMounted(async () => {
    try {
        apply(await systemApi.getPayments())
    } catch (err) {
        pushToast('error', `读取支付设置失败：${errorText(err)}`)
    }
})

/** 已保存的渠道转成提交格式：密钥留空，表示沿用服务端的值 */
function toReq(ch: PaymentChannelView): PaymentChannelReq {
    return {
        code: ch.code,
        kind: ch.kind,
        name: ch.name,
        description: ch.description,
        enabled: ch.enabled,
        config: { ...ch.config },
    }
}

async function persist(list: PaymentChannelReq[], url = savedPublicUrl.value) {
    apply(await systemApi.updatePayments({ public_url: url, channels: list }))
}

/** 页面顶部「保存设置」：保存站点地址（渠道已经是最新的） */
async function save() {
    if (!loaded.value || publicUrl.value.trim().replace(/\/+$/, '') === savedPublicUrl.value) return
    await persist(channels.value.map(toReq), publicUrl.value)
}
defineExpose({ save })

const busy = ref(false)
async function run(list: PaymentChannelReq[], done: string) {
    busy.value = true
    try {
        await persist(list)
        pushToast('success', done)
        return true
    } catch (err) {
        pushToast('error', errorText(err))
        return false
    } finally {
        busy.value = false
    }
}

function toggle(ch: PaymentChannelView, enabled: boolean) {
    const list = channels.value.map((c) => (c.code === ch.code ? { ...toReq(c), enabled } : toReq(c)))
    void run(list, `已${enabled ? '启用' : '停用'}「${ch.name}」`)
}

function move(index: number, delta: number) {
    const list = channels.value.map(toReq)
    const [item] = list.splice(index, 1)
    list.splice(index + delta, 0, item)
    void run(list, '已调整顺序')
}

function remove(ch: PaymentChannelView) {
    const msg = `确定删除支付方式「${ch.name}」？\n还没付款的订单之后再付款，回调会找不到这个渠道；只想暂停收款可以改为停用。`
    if (!window.confirm(msg)) return
    void run(channels.value.filter((c) => c.code !== ch.code).map(toReq), `已删除「${ch.name}」`)
}

const copied = ref('')
async function copy(text: string) {
    try {
        await navigator.clipboard.writeText(text)
        copied.value = text
        setTimeout(() => (copied.value = copied.value === text ? '' : copied.value), 1500)
    } catch {
        pushToast('warning', '复制失败，请手动选择复制')
    }
}

function useCurrentOrigin() {
    publicUrl.value = window.location.origin
}

// ---- 添加 / 编辑渠道 ----
const modalOpen = ref(false)
/** 编辑中的原渠道代码；新增时为 null */
const editingCode = ref<string | null>(null)
const draftKind = ref('')
const draft = ref<PaymentChannelReq>({ code: '', kind: '', name: '', description: '', enabled: true, config: {} })
const draftGateway = computed(() => gatewayOf(draftKind.value))
const draftSecretsSet = computed(() => channels.value.find((c) => c.code === editingCode.value)?.secrets_set ?? [])
const draftWebhook = computed(() => {
    const base = savedPublicUrl.value || publicUrl.value.trim().replace(/\/+$/, '')
    if (!draftGateway.value?.uses_webhook || !base || !draft.value.code) return ''
    return `${base}/api/v1/payments/webhook/${draft.value.code.trim().toLowerCase()}`
})

function suggestCode(kind: string) {
    const taken = new Set(channels.value.map((c) => c.code))
    if (!taken.has(kind)) return kind
    let n = 2
    while (taken.has(`${kind}-${n}`)) n += 1
    return `${kind}-${n}`
}

function openCreate() {
    editingCode.value = null
    draftKind.value = ''
    modalOpen.value = true
}

function pickKind(g: PaymentGatewayMeta) {
    draftKind.value = g.kind
    const config: Record<string, string> = {}
    for (const f of g.fields) if (f.default) config[f.key] = f.default
    draft.value = {
        code: suggestCode(g.kind),
        kind: g.kind,
        name: g.label,
        description: '',
        enabled: true,
        config,
    }
}

function openEdit(ch: PaymentChannelView) {
    editingCode.value = ch.code
    draftKind.value = ch.kind
    const config = { ...ch.config }
    for (const f of gatewayOf(ch.kind)?.fields ?? []) {
        if (f.kind === 'secret') config[f.key] = ''
        else if (config[f.key] === undefined) config[f.key] = f.default
    }
    draft.value = { ...toReq(ch), config }
    modalOpen.value = true
}

function fieldPlaceholder(f: PaymentFieldSpec) {
    if (f.kind === 'secret' && draftSecretsSet.value.includes(f.key)) return '已保存，留空则不修改'
    return f.placeholder
}

async function saveDraft() {
    const next = { ...draft.value, code: draft.value.code.trim().toLowerCase(), name: draft.value.name.trim() }
    const list = channels.value.map(toReq)
    const index = list.findIndex((c) => c.code === editingCode.value)
    if (index >= 0) list[index] = next
    else list.push(next)
    const ok = await run(list, editingCode.value ? `已保存「${next.name}」` : `已添加「${next.name}」`)
    if (ok) modalOpen.value = false
}

const enabledCount = computed(() => channels.value.filter((c) => c.enabled).length)
const needsUrl = computed(() => !savedPublicUrl.value && channels.value.some((c) => gatewayOf(c.kind)?.uses_webhook))
</script>

<template>
    <section class="flex flex-col gap-5">
        <div class="panel p-5">
            <h2 class="text-[16px] font-semibold">支付设置</h2>
            <p class="sub mt-1 !text-[12.5px]">
                用户在门户下单时可选的支付方式。在线支付付款成功后由支付平台回调本面板，订单自动开通。
            </p>
        </div>

        <div class="panel px-5 py-4">
            <label class="field-label !text-[13px] !normal-case" for="pay-public-url">站点地址</label>
            <div class="flex flex-col gap-2 sm:flex-row">
                <input
                    id="pay-public-url"
                    v-model="publicUrl"
                    type="url"
                    class="input input-sm num w-full sm:max-w-md"
                    placeholder="https://panel.example.com"
                    :disabled="!canUpdate" />
                <button
                    v-if="canUpdate && publicUrl.trim() === ''"
                    type="button"
                    class="btn btn-sm h-8 min-h-8 border-base-300 bg-base-100 px-3.5 text-[12.5px] font-normal shadow-none"
                    @click="useCurrentOrigin">
                    填入当前地址
                </button>
            </div>
            <p class="sub mt-1.5 !text-[12px]">
                用户和支付平台都要能访问到的面板地址，用来拼出付款后的返回页和回调地址。修改后点右上角「保存设置」。
            </p>
        </div>

        <div class="panel overflow-hidden">
            <div class="flex items-center justify-between gap-3 border-b border-base-300/60 px-5 py-3">
                <div class="text-[13.5px] font-medium">
                    支付方式
                    <span class="num ml-1 text-[12px] font-normal text-base-content/50">
                        {{ enabledCount }} / {{ channels.length }} 已启用
                    </span>
                </div>
                <button
                    v-if="canUpdate"
                    type="button"
                    class="btn btn-primary btn-xs h-7 min-h-7 px-3 text-[11.5px]"
                    :disabled="!loaded"
                    @click="openCreate">
                    + 添加支付方式
                </button>
            </div>

            <p
                v-if="needsUrl"
                class="border-b border-base-300/60 bg-warning/[0.07] px-5 py-2.5 text-[12.5px] text-warning">
                还没有填写站点地址，在线支付渠道无法启用。
            </p>

            <div
                v-if="loaded && channels.length === 0"
                class="px-5 py-10 text-center text-[12.5px] text-base-content/55">
                没有任何支付方式，用户只能领取免费套餐。
            </div>

            <ul class="divide-y divide-base-300/60">
                <li
                    v-for="(ch, i) in channels"
                    :key="ch.code"
                    class="flex flex-wrap items-start gap-x-4 gap-y-2 px-5 py-4">
                    <div class="flex shrink-0 flex-col" :class="{ invisible: !canUpdate || channels.length < 2 }">
                        <button
                            type="button"
                            class="flex h-5 w-5 items-center justify-center rounded text-base-content/45 hover:bg-base-content/[0.07] hover:text-base-content disabled:opacity-30"
                            :disabled="i === 0 || busy"
                            aria-label="上移"
                            @click="move(i, -1)">
                            <svg
                                viewBox="0 0 24 24"
                                class="h-3.5 w-3.5"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2"
                                aria-hidden="true">
                                <path d="m6 15 6-6 6 6" />
                            </svg>
                        </button>
                        <button
                            type="button"
                            class="flex h-5 w-5 items-center justify-center rounded text-base-content/45 hover:bg-base-content/[0.07] hover:text-base-content disabled:opacity-30"
                            :disabled="i === channels.length - 1 || busy"
                            aria-label="下移"
                            @click="move(i, 1)">
                            <svg
                                viewBox="0 0 24 24"
                                class="h-3.5 w-3.5"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2"
                                aria-hidden="true">
                                <path d="m6 9 6 6 6-6" />
                            </svg>
                        </button>
                    </div>

                    <div class="min-w-0 flex-1 basis-64">
                        <div class="flex flex-wrap items-center gap-2">
                            <span class="text-[14px] font-medium">{{ ch.name }}</span>
                            <span class="rounded bg-base-content/[0.07] px-1.5 py-0.5 text-[11px] text-base-content/65">
                                {{ gatewayOf(ch.kind)?.label ?? ch.kind }}
                            </span>
                            <span class="num text-[11.5px] text-base-content/45">{{ ch.code }}</span>
                        </div>
                        <p v-if="ch.description" class="sub mt-1 !text-[12px]">{{ ch.description }}</p>
                        <div v-if="ch.webhook_url" class="mt-1.5 flex min-w-0 items-center gap-1.5 text-[11.5px]">
                            <span class="shrink-0 text-base-content/50">回调地址</span>
                            <code
                                class="num truncate rounded bg-base-content/[0.05] px-1.5 py-0.5 text-base-content/75">
                                {{ ch.webhook_url }}
                            </code>
                            <button type="button" class="act shrink-0 !text-primary" @click="copy(ch.webhook_url)">
                                {{ copied === ch.webhook_url ? '已复制' : '复制' }}
                            </button>
                        </div>
                    </div>

                    <div class="flex shrink-0 items-center gap-3">
                        <div v-if="canUpdate" class="flex gap-1">
                            <button type="button" class="act" @click="openEdit(ch)">配置</button>
                            <button type="button" class="act text-error hover:!bg-error/10" @click="remove(ch)">
                                删除
                            </button>
                        </div>
                        <Switch
                            :model-value="ch.enabled"
                            :disabled="!canUpdate || busy"
                            :label="`启用 ${ch.name}`"
                            @update:model-value="(v: boolean) => toggle(ch, v)" />
                    </div>
                </li>
            </ul>
        </div>

        <ModalShell
            :open="modalOpen"
            :title="
                editingCode ? `配置「${draft.name}」` : draftGateway ? `添加 ${draftGateway.label}` : '添加支付方式'
            "
            :subtitle="draftGateway?.description ?? '选择要接入的支付平台'"
            width="max-w-xl"
            @close="modalOpen = false">
            <!-- 第一步：选网关 -->
            <div v-if="!draftGateway" class="grid grid-cols-1 gap-2 sm:grid-cols-2">
                <button
                    v-for="g in gateways"
                    :key="g.kind"
                    type="button"
                    class="flex flex-col items-start gap-1 rounded-lg border border-base-300 px-3.5 py-3 text-left transition-colors hover:border-primary/50 hover:bg-primary/[0.04]"
                    @click="pickKind(g)">
                    <span class="text-[13.5px] font-medium">{{ g.label }}</span>
                    <span class="text-[12px] leading-relaxed text-base-content/60">{{ g.description }}</span>
                    <span v-if="g.currencies.length" class="text-[11px] text-base-content/45">
                        仅支持 {{ g.currencies.join(' / ') }} 计价
                    </span>
                </button>
            </div>

            <!-- 第二步：填配置 -->
            <form v-else id="payment-channel-form" class="flex flex-col gap-3.5" @submit.prevent="saveDraft">
                <div class="grid grid-cols-1 gap-3 sm:grid-cols-[minmax(0,1fr)_11rem]">
                    <div>
                        <label class="field-label" for="pay-name">显示名称</label>
                        <input
                            id="pay-name"
                            v-model="draft.name"
                            type="text"
                            maxlength="40"
                            class="input input-sm w-full"
                            placeholder="用户在下单页看到的名字"
                            data-autofocus
                            required />
                    </div>
                    <div>
                        <label class="field-label" for="pay-code">渠道代码</label>
                        <input
                            id="pay-code"
                            v-model="draft.code"
                            type="text"
                            maxlength="32"
                            class="input input-sm num w-full lowercase"
                            :disabled="editingCode !== null"
                            required />
                    </div>
                </div>
                <div>
                    <label class="field-label" for="pay-desc">说明（可留空）</label>
                    <input
                        id="pay-desc"
                        v-model="draft.description"
                        type="text"
                        maxlength="200"
                        class="input input-sm w-full"
                        placeholder="显示在下单页的补充说明" />
                </div>

                <div v-for="f in draftGateway.fields" :key="f.key">
                    <label class="field-label" :for="`pay-f-${f.key}`">
                        {{ f.label }}
                        <span v-if="f.required" class="ml-0.5 text-error">*</span>
                    </label>
                    <Select v-if="f.kind === 'select'" v-model="draft.config[f.key]" :options="f.options" />
                    <textarea
                        v-else-if="f.kind === 'textarea'"
                        :id="`pay-f-${f.key}`"
                        v-model="draft.config[f.key]"
                        rows="3"
                        class="textarea textarea-sm w-full text-[13px] leading-relaxed"
                        :placeholder="fieldPlaceholder(f)" />
                    <input
                        v-else
                        :id="`pay-f-${f.key}`"
                        v-model="draft.config[f.key]"
                        :type="f.kind === 'secret' ? 'password' : f.kind === 'url' ? 'url' : 'text'"
                        :autocomplete="f.kind === 'secret' ? 'new-password' : 'off'"
                        class="input input-sm w-full"
                        :class="{ num: f.kind !== 'text' }"
                        :placeholder="fieldPlaceholder(f)" />
                    <p v-if="f.help" class="sub mt-1 !text-[11.5px]">{{ f.help }}</p>
                </div>

                <div
                    v-if="draftGateway.uses_webhook"
                    class="rounded-lg border border-base-300/70 bg-base-content/[0.025] px-3.5 py-3 text-[12px]">
                    <div class="font-medium">回调地址</div>
                    <div v-if="draftWebhook" class="mt-1 flex min-w-0 items-center gap-1.5">
                        <code class="num truncate text-base-content/75">{{ draftWebhook }}</code>
                        <button type="button" class="act shrink-0 !text-primary" @click="copy(draftWebhook)">
                            {{ copied === draftWebhook ? '已复制' : '复制' }}
                        </button>
                    </div>
                    <p v-else class="mt-1 text-warning">先在上方填写站点地址并保存，才会生成回调地址。</p>
                    <p v-if="draftGateway.webhook_help" class="sub mt-1.5 !text-[11.5px] leading-relaxed">
                        {{ draftGateway.webhook_help }}
                    </p>
                    <a
                        v-if="draftGateway.docs_url"
                        :href="draftGateway.docs_url"
                        target="_blank"
                        rel="noopener noreferrer"
                        class="mt-1.5 inline-block text-[11.5px] text-primary hover:underline">
                        打开 {{ draftGateway.label }} 后台 ↗
                    </a>
                </div>

                <div class="flex items-center justify-between gap-4">
                    <span class="text-[13px]">启用</span>
                    <Switch v-model="draft.enabled" label="启用" />
                </div>
            </form>

            <template #footer>
                <button
                    v-if="draftGateway && !editingCode"
                    type="button"
                    class="btn btn-ghost btn-sm mr-auto h-8 min-h-8"
                    @click="draftKind = ''">
                    ← 换一种
                </button>
                <button type="button" class="btn btn-ghost btn-sm h-8 min-h-8" @click="modalOpen = false">取消</button>
                <button
                    v-if="draftGateway"
                    type="submit"
                    form="payment-channel-form"
                    class="btn btn-primary btn-sm h-8 min-h-8"
                    :disabled="busy">
                    <span v-if="busy" class="loading loading-spinner loading-xs" />
                    {{ editingCode ? '保存' : '添加' }}
                </button>
            </template>
        </ModalShell>
    </section>
</template>
