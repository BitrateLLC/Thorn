<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useToast } from '../../composables/useToast'
import type { PaymentFieldSpec } from '../../shared/api/models'
import {
    type ProviderConfigReq,
    type ProviderConfigView,
    type ProviderMeta,
    type SigninSettingsView,
    signinApi,
} from '../../shared/api/modules/signin'
import ModalShell from '../layout/ModalShell.vue'
import RowActions from '../ui/RowActions.vue'
import Select from '../ui/Select.vue'
import Switch from '../ui/Switch.vue'

/**
 * 登录方式：面板地址、Passkey、邮箱验证码登录，以及第三方登录（OIDC / Google / GitHub / Telegram）。
 * 第三方登录的增删改和启停立即保存；上面三项随页面顶部的「保存设置」一起保存（见 save）。
 */
defineProps<{ canUpdate: boolean }>()

const { pushToast } = useToast()

const loaded = ref(false)
const publicUrl = ref('')
const passkey = ref(false)
const emailCode = ref(false)
const saved = ref<SigninSettingsView | null>(null)
const providers = ref<ProviderConfigView[]>([])
const kinds = ref<ProviderMeta[]>([])

const kindOf = (kind: string) => kinds.value.find((k) => k.kind === kind)
const errorText = (err: unknown) => (err instanceof Error ? err.message : String(err))

function apply(view: SigninSettingsView) {
    saved.value = view
    publicUrl.value = view.public_url
    passkey.value = view.passkey
    emailCode.value = view.email_code
    providers.value = view.providers
    kinds.value = view.kinds
    loaded.value = true
}

onMounted(async () => {
    try {
        apply(await signinApi.getSettings())
    } catch (err) {
        pushToast('error', `读取登录设置失败：${errorText(err)}`)
    }
})

/** 已保存的登录方式转成提交格式：密钥留空，表示沿用服务端的值 */
const toReq = (p: ProviderConfigView): ProviderConfigReq => ({
    code: p.code,
    kind: p.kind,
    name: p.name,
    enabled: p.enabled,
    config: { ...p.config },
})

async function persist(list: ProviderConfigReq[], top = saved.value) {
    if (!top) return
    apply(
        await signinApi.updateSettings({
            public_url: top.public_url,
            passkey: top.passkey,
            email_code: top.email_code,
            providers: list,
        }),
    )
}

/** 页面顶部「保存设置」：保存面板地址和两个开关（第三方登录已经是最新的） */
async function save() {
    const s = saved.value
    if (!loaded.value || !s) return
    const url = publicUrl.value.trim().replace(/\/+$/, '')
    if (url === s.public_url && passkey.value === s.passkey && emailCode.value === s.email_code) return
    await persist(providers.value.map(toReq), {
        ...s,
        public_url: url,
        passkey: passkey.value,
        email_code: emailCode.value,
    })
}
defineExpose({ save })

const busy = ref(false)
async function run(list: ProviderConfigReq[], done: string) {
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

function toggle(p: ProviderConfigView, enabled: boolean) {
    const list = providers.value.map((c) => (c.code === p.code ? { ...toReq(c), enabled } : toReq(c)))
    void run(list, `已${enabled ? '启用' : '停用'}「${p.name}」`)
}

function remove(p: ProviderConfigView) {
    const msg = `确定删除登录方式「${p.name}」？\n已经绑定它的用户不能再用它登录；只想暂停可以改为停用。`
    if (!window.confirm(msg)) return
    void run(providers.value.filter((c) => c.code !== p.code).map(toReq), `已删除「${p.name}」`)
}

function useCurrentOrigin() {
    publicUrl.value = window.location.origin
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

// ---- 添加 / 编辑 ----
const modalOpen = ref(false)
const editingCode = ref<string | null>(null)
const draftKind = ref('')
const draft = ref<ProviderConfigReq>({ code: '', kind: '', name: '', enabled: true, config: {} })
const draftMeta = computed(() => kindOf(draftKind.value))
const draftSecretsSet = computed(() => providers.value.find((p) => p.code === editingCode.value)?.secrets_set ?? [])
const draftCallback = computed(() => {
    const base = saved.value?.public_url || publicUrl.value.trim().replace(/\/+$/, '')
    if (draftMeta.value?.flow !== 'redirect' || !base || !draft.value.code) return ''
    return `${base}/api/v1/auth/external/${draft.value.code.trim().toLowerCase()}/callback`
})

function suggestCode(kind: string) {
    const taken = new Set(providers.value.map((p) => p.code))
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

function pickKind(m: ProviderMeta) {
    draftKind.value = m.kind
    const config: Record<string, string> = {}
    for (const f of m.fields) if (f.default) config[f.key] = f.default
    draft.value = { code: suggestCode(m.kind), kind: m.kind, name: m.label, enabled: true, config }
}

function openEdit(p: ProviderConfigView) {
    editingCode.value = p.code
    draftKind.value = p.kind
    const config = { ...p.config }
    for (const f of kindOf(p.kind)?.fields ?? []) {
        if (f.kind === 'secret') config[f.key] = ''
        else if (config[f.key] === undefined) config[f.key] = f.default
    }
    draft.value = { ...toReq(p), config }
    modalOpen.value = true
}

function fieldPlaceholder(f: PaymentFieldSpec) {
    if (f.kind === 'secret' && draftSecretsSet.value.includes(f.key)) return '已保存，留空则不修改（改了地址需重填）'
    return f.placeholder
}

async function saveDraft() {
    const next = { ...draft.value, code: draft.value.code.trim().toLowerCase(), name: draft.value.name.trim() }
    const list = providers.value.map(toReq)
    const index = list.findIndex((p) => p.code === editingCode.value)
    if (index >= 0) list[index] = next
    else list.push(next)
    const ok = await run(list, editingCode.value ? `已保存「${next.name}」` : `已添加「${next.name}」`)
    if (ok) modalOpen.value = false
}
</script>

<template>
    <section class="flex flex-col gap-5">
        <div class="panel p-5">
            <h2 class="text-[16px] font-semibold">登录方式</h2>
            <p class="sub mt-1 !text-[12.5px]">
                除了用户名和密码，还可以让用户用 Passkey、邮箱验证码或第三方账户登录。用户自己的两步验证、Passkey
                和绑定在「个人资料 → 登录与安全」里管理。
            </p>
        </div>

        <div class="panel divide-y divide-base-300/60">
            <div class="px-5 py-4">
                <label class="field-label !text-[13px] !normal-case" for="signin-public-url">面板地址</label>
                <div class="flex flex-col gap-2 sm:flex-row">
                    <input
                        id="signin-public-url"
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
                    用户在浏览器里打开面板的地址。第三方登录的回调地址由它拼出，Passkey 也绑定在这个域名上——改了域名，已添加的 Passkey 就不能用了。
                </p>
            </div>
            <div class="flex items-center justify-between gap-4 px-5 py-4">
                <div class="min-w-0">
                    <div class="text-[13.5px] font-medium">Passkey 登录</div>
                    <p class="sub mt-1 !text-[12.5px]">
                        用户在个人资料里添加 Passkey 后，可以用指纹、面容或设备 PIN 直接登录，免密码、免两步验证。需要 HTTPS。
                    </p>
                </div>
                <Switch v-model="passkey" label="Passkey 登录" :disabled="!canUpdate" />
            </div>
            <div class="flex items-center justify-between gap-4 px-5 py-4">
                <div class="min-w-0">
                    <div class="text-[13.5px] font-medium">邮箱验证码登录</div>
                    <p class="sub mt-1 !text-[12.5px]">
                        把一次性验证码发到账户绑定的邮箱来登录。需要先在「邮件设置」里开启发信。开了两步验证的账户还要再输入验证码。
                    </p>
                </div>
                <Switch v-model="emailCode" label="邮箱验证码登录" :disabled="!canUpdate" />
            </div>
        </div>

        <div class="panel overflow-hidden">
            <div class="flex items-center justify-between gap-3 border-b border-base-300/60 px-5 py-3">
                <div class="text-[13.5px] font-medium">
                    第三方登录
                    <span class="num ml-1 text-[12px] font-normal text-base-content/50">
                        {{ providers.filter((p) => p.enabled).length }} / {{ providers.length }} 已启用
                    </span>
                </div>
                <button
                    v-if="canUpdate"
                    type="button"
                    class="btn btn-primary btn-xs h-7 min-h-7 px-3 text-[11.5px]"
                    :disabled="!loaded"
                    @click="openCreate">
                    + 添加登录方式
                </button>
            </div>
            <p class="border-b border-base-300/60 px-5 py-2.5 text-[12px] text-base-content/60">
                第三方账户第一次登录时：已绑定的直接登录；提供方验证过的邮箱和某个账户一致时登录该账户并自动绑定；
                都不是时，开放注册就自动创建新账户，否则拒绝。管理员账户也能用第三方登录，后台权限检查不变。
            </p>
            <div
                v-if="loaded && providers.length === 0"
                class="px-5 py-10 text-center text-[12.5px] text-base-content/55">
                还没有第三方登录。
            </div>
            <ul class="divide-y divide-base-300/60">
                <li v-for="p in providers" :key="p.code" class="flex flex-wrap items-start gap-x-4 gap-y-2 px-5 py-4">
                    <div class="min-w-0 flex-1 basis-64">
                        <div class="flex flex-wrap items-center gap-2">
                            <span class="text-[14px] font-medium">{{ p.name }}</span>
                            <span class="rounded bg-base-content/[0.07] px-1.5 py-0.5 text-[11px] text-base-content/65">
                                {{ kindOf(p.kind)?.label ?? p.kind }}
                            </span>
                            <span class="num text-[11.5px] text-base-content/45">{{ p.code }}</span>
                        </div>
                        <div v-if="p.callback_url" class="mt-1.5 flex min-w-0 items-center gap-1.5 text-[11.5px]">
                            <span class="shrink-0 text-base-content/50">回调地址</span>
                            <code class="num truncate rounded bg-base-content/[0.05] px-1.5 py-0.5 text-base-content/75">
                                {{ p.callback_url }}
                            </code>
                            <button type="button" class="act shrink-0 !text-primary" @click="copy(p.callback_url)">
                                {{ copied === p.callback_url ? '已复制' : '复制' }}
                            </button>
                        </div>
                    </div>
                    <div class="flex shrink-0 items-center gap-3">
                        <Switch
                            :model-value="p.enabled"
                            :disabled="!canUpdate || busy"
                            :label="`启用 ${p.name}`"
                            @update:model-value="(v: boolean) => toggle(p, v)" />
                        <RowActions
                            :items="[
                                { label: '配置', hidden: !canUpdate, onSelect: () => openEdit(p) },
                                { label: '删除', danger: true, hidden: !canUpdate, onSelect: () => remove(p) },
                            ]" />
                    </div>
                </li>
            </ul>
        </div>

        <ModalShell
            :open="modalOpen"
            :title="editingCode ? `配置「${draft.name}」` : draftMeta ? `添加 ${draftMeta.label}` : '添加登录方式'"
            :subtitle="draftMeta?.help ?? '选择要接入的身份提供方'"
            width="max-w-xl"
            @close="modalOpen = false">
            <div v-if="!draftMeta" class="grid grid-cols-1 gap-2 sm:grid-cols-2">
                <button
                    v-for="m in kinds"
                    :key="m.kind"
                    type="button"
                    class="flex flex-col items-start gap-1 rounded-lg border border-base-300 px-3.5 py-3 text-left transition-colors hover:border-primary/50 hover:bg-primary/[0.04]"
                    @click="pickKind(m)">
                    <span class="text-[13.5px] font-medium">{{ m.label }}</span>
                    <span class="text-[12px] leading-relaxed text-base-content/60">{{ m.help }}</span>
                </button>
            </div>

            <form v-else id="signin-provider-form" class="flex flex-col gap-3.5" @submit.prevent="saveDraft">
                <div class="grid grid-cols-1 gap-3 sm:grid-cols-[minmax(0,1fr)_11rem]">
                    <div>
                        <label class="field-label" for="signin-name">按钮名称</label>
                        <input
                            id="signin-name"
                            v-model="draft.name"
                            type="text"
                            maxlength="40"
                            class="input input-sm w-full"
                            placeholder="登录页按钮上显示「使用 … 登录」"
                            data-autofocus
                            required />
                    </div>
                    <div>
                        <label class="field-label" for="signin-code">代码</label>
                        <input
                            id="signin-code"
                            v-model="draft.code"
                            type="text"
                            maxlength="32"
                            class="input input-sm num w-full lowercase"
                            :disabled="editingCode !== null"
                            required />
                    </div>
                </div>

                <div v-for="f in draftMeta.fields" :key="f.key">
                    <label class="field-label" :for="`signin-f-${f.key}`">
                        {{ f.label }}
                        <span v-if="f.required" class="ml-0.5 text-error">*</span>
                    </label>
                    <Select v-if="f.kind === 'select'" v-model="draft.config[f.key]" :options="f.options" />
                    <input
                        v-else
                        :id="`signin-f-${f.key}`"
                        v-model="draft.config[f.key]"
                        :type="f.kind === 'secret' ? 'password' : f.kind === 'url' ? 'url' : 'text'"
                        :autocomplete="f.kind === 'secret' ? 'new-password' : 'off'"
                        class="input input-sm w-full"
                        :class="{ num: f.kind !== 'text' }"
                        :placeholder="fieldPlaceholder(f)" />
                    <p v-if="f.help" class="sub mt-1 !text-[11.5px]">{{ f.help }}</p>
                </div>

                <div
                    v-if="draftMeta.flow === 'redirect'"
                    class="rounded-lg border border-base-300/70 bg-base-content/[0.025] px-3.5 py-3 text-[12px]">
                    <div class="font-medium">回调地址</div>
                    <div v-if="draftCallback" class="mt-1 flex min-w-0 items-center gap-1.5">
                        <code class="num truncate text-base-content/75">{{ draftCallback }}</code>
                        <button type="button" class="act shrink-0 !text-primary" @click="copy(draftCallback)">
                            {{ copied === draftCallback ? '已复制' : '复制' }}
                        </button>
                    </div>
                    <p v-else class="mt-1 text-warning">先在上方填写面板地址并保存，才会生成回调地址。</p>
                </div>

                <div class="flex items-center justify-between gap-4">
                    <span class="text-[13px]">启用</span>
                    <Switch v-model="draft.enabled" label="启用" />
                </div>
            </form>

            <template #footer>
                <button
                    v-if="draftMeta && !editingCode"
                    type="button"
                    class="btn btn-ghost btn-sm mr-auto h-8 min-h-8"
                    @click="draftKind = ''">
                    ← 换一种
                </button>
                <button type="button" class="btn btn-ghost btn-sm h-8 min-h-8" @click="modalOpen = false">取消</button>
                <button
                    v-if="draftMeta"
                    type="submit"
                    form="signin-provider-form"
                    class="btn btn-primary btn-sm h-8 min-h-8"
                    :disabled="busy">
                    <span v-if="busy" class="loading loading-spinner loading-xs" />
                    {{ editingCode ? '保存' : '添加' }}
                </button>
            </template>
        </ModalShell>
    </section>
</template>
