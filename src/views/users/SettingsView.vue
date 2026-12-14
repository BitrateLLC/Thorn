<script setup lang="ts">
import { defineAsyncComponent, onMounted, ref, watch } from 'vue'
import ModuleHeader from '../../components/layout/ModuleHeader.vue'
import Switch from '../../components/ui/Switch.vue'
import Select from '../../components/ui/Select.vue'
import PaymentSettings from '../../components/settings/PaymentSettings.vue'
// Monaco 体积较大，切到「模板管理」时再按需加载
const TemplateManager = defineAsyncComponent(() => import('../../components/subscriptions/TemplateManager.vue'))
import { useAuth } from '../../composables/useAuth'
import { useToast } from '../../composables/useToast'
import { systemApi } from '../../shared/api/modules/system'
import type { MailSecurity, NotificationSettingsReq, NotificationSettingsView } from '../../shared/api/models'

const { pushToast } = useToast()
const { hasPermission, user } = useAuth()
const canUpdate = hasPermission('system:update')

type SectionId = 'site' | 'security' | 'subscription' | 'payment' | 'nodes' | 'mail' | 'notify' | 'templates'

const sections: { id: SectionId; label: string; icon: string[] }[] = [
    { id: 'site', label: '站点设置', icon: ['M4 6h16v12H4z', 'M4 9h16'] },
    { id: 'security', label: '安全设置', icon: ['M12 3.5 19 6v5c0 4-2.9 7.3-7 8.5-4.1-1.2-7-4.5-7-8.5V6Z'] },
    { id: 'subscription', label: '订阅设置', icon: ['M4 7h16M4 12h10M4 17h6', 'M16 15l3 3 3-3'] },
    { id: 'payment', label: '支付设置', icon: ['M3.5 6.5h17v11h-17z', 'M3.5 10h17', 'M7 14.5h3'] },
    {
        id: 'nodes',
        label: '节点设置',
        icon: [
            'M12 4.5a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 0 1 0-4.4Z',
            'M5.5 15.1a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 0 1 0-4.4Z',
            'M18.5 15.1a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 0 1 0-4.4Z',
            'M12 8.9v2.2M10.4 11.9 6.9 14.6M13.6 11.9l3.5 2.7',
        ],
    },
    { id: 'mail', label: '邮件设置', icon: ['M3.5 6.5h17v11h-17z', 'm3.5 7 8.5 6 8.5-6'] },
    { id: 'notify', label: '通知设置', icon: ['M6 9a6 6 0 1 1 12 0c0 5 2 6 2 6H4s2-1 2-6Z', 'M10 19a2 2 0 0 0 4 0'] },
    { id: 'templates', label: '模板管理', icon: ['M5 4.5h14v15H5z', 'M8 8h8M8 12h8M8 16h5'] },
]

const active = ref<SectionId>('site')

/** 站点、安全、订阅、节点设置：暂存 localStorage；邮件与通知设置保存在服务端 */
const STORAGE_KEY = 'thorn-settings'
const defaults = {
    site_name: 'Thorn',
    site_desc: 'Rose Agent 控制面板',
    site_url: 'https://panel.example.com',
    force_https: true,
    logo_url: '',
    sub_domain: 'https://sub.example.com',
    session_days: 7,
    login_lock: true,
    register_open: true,
    trial_days: 3,
    report_interval: 15,
    auto_sync: true,
}
type Settings = typeof defaults

const form = ref<Settings>({ ...defaults })

onMounted(() => {
    try {
        const raw = localStorage.getItem(STORAGE_KEY)
        // 旧版把邮件与 Telegram 设置也存在这里，只取仍属于本地的字段
        if (raw) {
            const saved = JSON.parse(raw) as Partial<Settings>
            form.value = { ...defaults }
            for (const key of Object.keys(defaults) as (keyof Settings)[]) {
                if (key in saved) (form.value as Record<string, unknown>)[key] = saved[key]
            }
        }
    } catch {
        /* ignore */
    }
    void loadNotify()
})

// ---- 邮件与 Telegram 通知（服务端） ----
const notify = ref<NotificationSettingsReq>({
    mail: {
        enabled: false,
        host: '',
        port: 465,
        security: 'tls',
        username: '',
        password: '',
        from_address: '',
        from_name: '',
        verify_register: false,
    },
    telegram: { enabled: false, bot_token: '', chat_id: '', api_base: '' },
    events: {
        machine_offline: true,
        sync_failed: true,
        order_paid: true,
        ticket_new: true,
        ticket_reply: true,
        expiry_reminder: true,
        expiry_reminder_days: 3,
    },
})
/** 服务端是否已保存密码 / Token（它们不会返回给浏览器） */
const passwordSet = ref(false)
const tokenSet = ref(false)

function applyNotify(v: NotificationSettingsView) {
    const { password_set, ...mail } = v.mail
    const { bot_token_set, ...telegram } = v.telegram
    notify.value = {
        mail: { ...mail, password: '' },
        telegram: { ...telegram, bot_token: '' },
        events: { ...v.events },
    }
    passwordSet.value = password_set
    tokenSet.value = bot_token_set
}

function errorText(err: unknown) {
    return err instanceof Error ? err.message : String(err)
}

async function loadNotify() {
    try {
        applyNotify(await systemApi.getNotifications())
    } catch (err) {
        pushToast('error', `读取通知设置失败：${errorText(err)}`)
    }
}

const SECURITY_PORTS: Record<MailSecurity, number> = { tls: 465, starttls: 587, none: 25 }
const securityOptions = [
    { value: 'tls', label: 'SSL / TLS（465）' },
    { value: 'starttls', label: 'STARTTLS（587）' },
    { value: 'none', label: '不加密（25，仅内网中继）' },
]
// 切换加密方式时，端口还是默认值就跟着换
watch(
    () => notify.value.mail.security,
    (next, prev) => {
        if (prev && notify.value.mail.port === SECURITY_PORTS[prev]) notify.value.mail.port = SECURITY_PORTS[next]
    },
)

const testMailTo = ref('')
watch(
    () => user.value?.email,
    (email) => {
        if (email && !testMailTo.value) testMailTo.value = email
    },
    { immediate: true },
)
const testingMail = ref(false)
const testingTelegram = ref(false)

async function sendTestMail() {
    if (!testMailTo.value.trim()) {
        pushToast('warning', '请填写测试收件地址')
        return
    }
    testingMail.value = true
    try {
        await systemApi.testMail(notify.value.mail, testMailTo.value.trim())
        pushToast('success', `测试邮件已发送到 ${testMailTo.value.trim()}`)
    } catch (err) {
        pushToast('error', errorText(err))
    } finally {
        testingMail.value = false
    }
}

async function sendTestTelegram() {
    testingTelegram.value = true
    try {
        await systemApi.testTelegram(notify.value.telegram)
        pushToast('success', '测试消息已发送，请查看 Telegram')
    } catch (err) {
        pushToast('error', errorText(err))
    } finally {
        testingTelegram.value = false
    }
}

const paymentSettings = ref<InstanceType<typeof PaymentSettings> | null>(null)

const saving = ref(false)
async function save() {
    saving.value = true
    try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(form.value))
        applyNotify(await systemApi.updateNotifications(notify.value))
        await paymentSettings.value?.save()
        pushToast('success', '系统设置已保存')
    } catch (err) {
        pushToast('error', `保存失败：${errorText(err)}`)
    } finally {
        saving.value = false
    }
}

// 切换分类时回到顶部
const scrollBox = ref<HTMLElement | null>(null)
watch(active, () => {
    scrollBox.value?.scrollTo({ top: 0 })
})

const sessionOptions = [
    { value: 1, label: '1 天' },
    { value: 7, label: '7 天' },
    { value: 30, label: '30 天' },
    { value: 90, label: '90 天' },
]
</script>

<template>
    <div class="flex min-h-full flex-col">
        <ModuleHeader title="系统设置">
            <template #actions>
                <button
                    v-if="canUpdate"
                    type="button"
                    class="btn btn-primary btn-sm h-8 min-h-8 px-3.5 text-[12px]"
                    :disabled="saving"
                    @click="save">
                    保存设置
                </button>
            </template>
        </ModuleHeader>

        <main class="page-shell flex flex-1 flex-col pt-4 pb-5">
            <div class="flex flex-col gap-4 lg:flex-row lg:items-start">
                <!-- 左侧分类 -->
                <aside class="panel shrink-0 p-1.5 lg:sticky lg:top-4 lg:w-48">
                    <nav class="flex flex-row gap-1 overflow-x-auto lg:flex-col">
                        <button
                            v-for="s in sections"
                            :key="s.id"
                            type="button"
                            class="flex shrink-0 items-center gap-2 rounded-md px-2.5 py-2 text-left text-[13.5px] whitespace-nowrap transition-colors"
                            :class="
                                active === s.id
                                    ? 'bg-primary/[0.08] font-medium text-primary'
                                    : 'text-base-content/65 hover:bg-base-content/[0.06] hover:text-base-content'
                            "
                            @click="active = s.id">
                            <svg
                                viewBox="0 0 24 24"
                                class="h-4 w-4 shrink-0"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="1.6"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true">
                                <path v-for="(d, i) in s.icon" :key="i" :d="d" />
                            </svg>
                            {{ s.label }}
                        </button>
                    </nav>
                </aside>

                <!-- 右侧表单 -->
                <div ref="scrollBox" class="min-w-0 flex-1">
                    <!-- 站点设置 -->
                    <section v-if="active === 'site'" class="flex flex-col gap-5">
                        <div class="panel p-5">
                            <h2 class="text-[16px] font-semibold">站点设置</h2>
                            <p class="sub mt-1 !text-[12.5px]">配置站点基本信息，包括名称、描述、地址与品牌标识。</p>
                        </div>

                        <div class="panel divide-y divide-base-300/60">
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">站点名称</label>
                                <input v-model="form.site_name" type="text" class="input input-sm w-full" />
                                <p class="sub mt-1.5 !text-[12.5px]">用于显示在浏览器标题、邮件与通知中的站点名称。</p>
                            </div>
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">站点描述</label>
                                <input v-model="form.site_desc" type="text" class="input input-sm w-full" />
                                <p class="sub mt-1.5 !text-[12.5px]">一句话说明这个面板的用途。</p>
                            </div>
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">站点网址</label>
                                <input v-model="form.site_url" type="url" class="input input-sm num w-full" />
                                <p class="sub mt-1.5 !text-[12.5px]">
                                    面板的对外访问地址，用于订阅链接与通知中的跳转。
                                </p>
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0">
                                    <div class="text-[13.5px] font-medium">强制 HTTPS</div>
                                    <p class="sub mt-1 !text-[12.5px]">
                                        开启后非 HTTPS 访问会被重定向，建议生产环境始终开启。
                                    </p>
                                </div>
                                <Switch v-model="form.force_https" label="强制 HTTPS" />
                            </div>
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">LOGO 地址</label>
                                <input
                                    v-model="form.logo_url"
                                    type="text"
                                    class="input input-sm num w-full"
                                    placeholder="https://cdn.example.com/logo.png" />
                                <p class="sub mt-1.5 !text-[12.5px]">留空则使用内置的 Thorn 标识。</p>
                            </div>
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">订阅域名</label>
                                <input v-model="form.sub_domain" type="url" class="input input-sm num w-full" />
                                <p class="sub mt-1.5 !text-[12.5px]">
                                    客户端拉取订阅时使用的域名，通常独立于面板域名。
                                </p>
                            </div>
                        </div>
                    </section>

                    <!-- 安全设置 -->
                    <section v-else-if="active === 'security'" class="flex flex-col gap-5">
                        <div class="panel p-5">
                            <h2 class="text-[16px] font-semibold">安全设置</h2>
                            <p class="sub mt-1 !text-[12.5px]">登录会话与访问控制策略。</p>
                        </div>
                        <div class="panel divide-y divide-base-300/60">
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">登录会话有效期</label>
                                <Select v-model="form.session_days" :options="sessionOptions" class="w-40" />
                                <p class="sub mt-1.5 !text-[12.5px]">超过有效期需要重新登录，建议 7 天。</p>
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0">
                                    <div class="text-[13.5px] font-medium">登录失败锁定</div>
                                    <p class="sub mt-1 !text-[12.5px]">同一来源 10 次失败后锁定 60 秒。</p>
                                </div>
                                <Switch v-model="form.login_lock" label="登录失败锁定" />
                            </div>
                        </div>
                    </section>

                    <!-- 订阅设置 -->
                    <section v-else-if="active === 'subscription'" class="flex flex-col gap-5">
                        <div class="panel p-5">
                            <h2 class="text-[16px] font-semibold">订阅设置</h2>
                            <p class="sub mt-1 !text-[12.5px]">注册策略与试用期。</p>
                        </div>
                        <div class="panel divide-y divide-base-300/60">
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0">
                                    <div class="text-[13.5px] font-medium">开放自助注册</div>
                                    <p class="sub mt-1 !text-[12.5px]">关闭后只能由管理员创建用户。</p>
                                </div>
                                <Switch v-model="form.register_open" label="开放自助注册" />
                            </div>
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">默认试用天数</label>
                                <input v-model.number="form.trial_days" type="number" class="input input-sm num w-32" />
                                <p class="sub mt-1.5 !text-[12.5px]">新注册用户赠送的试用时长。</p>
                            </div>
                        </div>
                    </section>

                    <!-- 节点设置 -->
                    <section v-else-if="active === 'nodes'" class="flex flex-col gap-5">
                        <div class="panel p-5">
                            <h2 class="text-[16px] font-semibold">节点设置</h2>
                            <p class="sub mt-1 !text-[12.5px]">Agent 上报与自动同步策略。</p>
                        </div>
                        <div class="panel divide-y divide-base-300/60">
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">指标上报间隔（秒）</label>
                                <input
                                    v-model.number="form.report_interval"
                                    type="number"
                                    class="input input-sm num w-32" />
                                <p class="sub mt-1.5 !text-[12.5px]">
                                    Agent 上报 CPU / 内存 / 流量的频率，建议 15 秒。
                                </p>
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0">
                                    <div class="text-[13.5px] font-medium">配置自动同步</div>
                                    <p class="sub mt-1 !text-[12.5px]">节点变更后自动推送到在线 Agent。</p>
                                </div>
                                <Switch v-model="form.auto_sync" label="配置自动同步" />
                            </div>
                        </div>
                    </section>

                    <!-- 邮件设置 -->
                    <section v-else-if="active === 'mail'" class="flex flex-col gap-5">
                        <div class="panel p-5">
                            <h2 class="text-[16px] font-semibold">邮件设置</h2>
                            <p class="sub mt-1 !text-[12.5px]">通过 SMTP 给用户发送订阅到期提醒等邮件。</p>
                        </div>
                        <div class="panel divide-y divide-base-300/60">
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0">
                                    <div class="text-[13.5px] font-medium">启用邮件发送</div>
                                    <p class="sub mt-1 !text-[12.5px]">关闭时不会发出任何邮件，测试邮件除外。</p>
                                </div>
                                <Switch v-model="notify.mail.enabled" label="启用邮件发送" />
                            </div>
                            <div class="grid grid-cols-1 gap-4 px-5 py-4 sm:grid-cols-[minmax(0,1fr)_9rem_13rem]">
                                <div>
                                    <label class="field-label !text-[13px] !normal-case">SMTP 主机</label>
                                    <input
                                        v-model="notify.mail.host"
                                        type="text"
                                        class="input input-sm num w-full"
                                        placeholder="smtp.example.com" />
                                </div>
                                <div>
                                    <label class="field-label !text-[13px] !normal-case">端口</label>
                                    <input
                                        v-model.number="notify.mail.port"
                                        type="number"
                                        min="1"
                                        max="65535"
                                        class="input input-sm num w-full" />
                                </div>
                                <div>
                                    <label class="field-label !text-[13px] !normal-case">加密方式</label>
                                    <Select v-model="notify.mail.security" :options="securityOptions" />
                                </div>
                            </div>
                            <div class="grid grid-cols-1 gap-4 px-5 py-4 sm:grid-cols-2">
                                <div>
                                    <label class="field-label !text-[13px] !normal-case">用户名</label>
                                    <input
                                        v-model="notify.mail.username"
                                        type="text"
                                        autocomplete="off"
                                        class="input input-sm w-full"
                                        placeholder="留空表示不认证" />
                                </div>
                                <div>
                                    <label class="field-label !text-[13px] !normal-case">密码 / 授权码</label>
                                    <input
                                        v-model="notify.mail.password"
                                        type="password"
                                        autocomplete="new-password"
                                        class="input input-sm w-full"
                                        :placeholder="passwordSet ? '已保存，留空则不修改' : ''" />
                                </div>
                            </div>
                            <div class="grid grid-cols-1 gap-4 px-5 py-4 sm:grid-cols-2">
                                <div>
                                    <label class="field-label !text-[13px] !normal-case">发件人地址</label>
                                    <input
                                        v-model="notify.mail.from_address"
                                        type="email"
                                        class="input input-sm num w-full"
                                        placeholder="noreply@example.com" />
                                </div>
                                <div>
                                    <label class="field-label !text-[13px] !normal-case">发件人名称</label>
                                    <input
                                        v-model="notify.mail.from_name"
                                        type="text"
                                        class="input input-sm w-full"
                                        placeholder="Thorn" />
                                </div>
                            </div>
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">发送测试邮件</label>
                                <div class="flex flex-col gap-2 sm:flex-row">
                                    <input
                                        v-model="testMailTo"
                                        type="email"
                                        class="input input-sm num w-full sm:max-w-sm"
                                        placeholder="收件地址" />
                                    <button
                                        v-if="canUpdate"
                                        type="button"
                                        class="btn btn-sm h-8 min-h-8 border-base-300 bg-base-100 px-3.5 text-[12.5px] font-normal shadow-none"
                                        :disabled="testingMail"
                                        @click="sendTestMail">
                                        <span v-if="testingMail" class="loading loading-spinner loading-xs" />
                                        发送测试邮件
                                    </button>
                                </div>
                                <p class="sub mt-1.5 !text-[12.5px]">使用当前页面上的设置发送，不需要先保存。</p>
                            </div>
                        </div>
                        <div class="panel divide-y divide-base-300/60">
                            <div class="px-5 py-3.5">
                                <h3 class="text-[14px] font-semibold">邮件用途</h3>
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0">
                                    <div class="text-[13.5px] font-medium">注册时验证邮箱</div>
                                    <p class="sub mt-1 !text-[12.5px]">
                                        新用户注册必须填写邮箱，并输入发到邮箱的验证码。开启邮件后，用户还可以用邮箱找回密码，换绑邮箱也需要验证。
                                    </p>
                                </div>
                                <Switch v-model="notify.mail.verify_register" label="注册时验证邮箱" />
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0">
                                    <div class="text-[13.5px] font-medium">工单回复通知</div>
                                    <p class="sub mt-1 !text-[12.5px]">
                                        客服回复工单后，给填写了邮箱的用户发邮件提醒。
                                    </p>
                                </div>
                                <Switch v-model="notify.events.ticket_reply" label="工单回复通知" />
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0">
                                    <div class="text-[13.5px] font-medium">订阅到期提醒</div>
                                    <p class="sub mt-1 !text-[12.5px]">
                                        给填写了邮箱的用户发提醒；同一个到期时间只提醒一次，续费后会重新提醒。
                                    </p>
                                </div>
                                <Switch v-model="notify.events.expiry_reminder" label="订阅到期提醒" />
                            </div>
                            <div v-if="notify.events.expiry_reminder" class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">提前天数</label>
                                <div class="flex items-center gap-2">
                                    <input
                                        v-model.number="notify.events.expiry_reminder_days"
                                        type="number"
                                        min="1"
                                        max="30"
                                        class="input input-sm num w-24" />
                                    <span class="text-[13px] text-base-content/60">天（1–30）</span>
                                </div>
                            </div>
                        </div>
                    </section>

                    <!-- 模板管理 -->
                    <TemplateManager v-else-if="active === 'templates'" />

                    <!-- 通知设置 -->
                    <section v-else-if="active === 'notify'" class="flex flex-col gap-5">
                        <div class="panel p-5">
                            <h2 class="text-[16px] font-semibold">通知设置</h2>
                            <p class="sub mt-1 !text-[12.5px]">
                                通过 Telegram 机器人向管理员推送机器离线、下发失败与新订单。
                            </p>
                        </div>
                        <div class="panel divide-y divide-base-300/60">
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0">
                                    <div class="text-[13.5px] font-medium">启用 Telegram 通知</div>
                                    <p class="sub mt-1 !text-[12.5px]">关闭时不会推送任何消息，测试消息除外。</p>
                                </div>
                                <Switch v-model="notify.telegram.enabled" label="启用 Telegram 通知" />
                            </div>
                            <div class="grid grid-cols-1 gap-4 px-5 py-4 sm:grid-cols-2">
                                <div>
                                    <label class="field-label !text-[13px] !normal-case">Bot Token</label>
                                    <input
                                        v-model="notify.telegram.bot_token"
                                        type="password"
                                        autocomplete="new-password"
                                        class="input input-sm num w-full"
                                        :placeholder="tokenSet ? '已保存，留空则不修改' : '123456:ABC-DEF...'" />
                                    <p class="sub mt-1.5 !text-[12.5px]">
                                        在 Telegram 里找 @BotFather 创建机器人获得。
                                    </p>
                                </div>
                                <div>
                                    <label class="field-label !text-[13px] !normal-case">Chat ID</label>
                                    <input
                                        v-model="notify.telegram.chat_id"
                                        type="text"
                                        class="input input-sm num w-full"
                                        placeholder="-1001234567890" />
                                    <p class="sub mt-1.5 !text-[12.5px]">
                                        接收通知的群组、频道或个人；机器人需已在其中。
                                    </p>
                                </div>
                            </div>
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">API 地址（可选）</label>
                                <input
                                    v-model="notify.telegram.api_base"
                                    type="url"
                                    class="input input-sm num w-full"
                                    placeholder="https://api.telegram.org" />
                                <p class="sub mt-1.5 !text-[12.5px]">
                                    面板无法直连 Telegram 时，可填反向代理地址；也可以给面板设置 HTTPS_PROXY 环境变量。
                                </p>
                            </div>
                            <div v-if="canUpdate" class="px-5 py-4">
                                <button
                                    type="button"
                                    class="btn btn-sm h-8 min-h-8 border-base-300 bg-base-100 px-3.5 text-[12.5px] font-normal shadow-none"
                                    :disabled="testingTelegram"
                                    @click="sendTestTelegram">
                                    <span v-if="testingTelegram" class="loading loading-spinner loading-xs" />
                                    发送测试消息
                                </button>
                                <span class="sub ml-2 !text-[12.5px]">使用当前页面上的设置，不需要先保存。</span>
                            </div>
                        </div>
                        <div class="panel divide-y divide-base-300/60">
                            <div class="px-5 py-3.5">
                                <h3 class="text-[14px] font-semibold">推送哪些事件</h3>
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0">
                                    <div class="text-[13.5px] font-medium">机器离线与恢复</div>
                                    <p class="sub mt-1 !text-[12.5px]">
                                        Agent 断开超过 2 分钟推送离线，重新连上后推送恢复；短暂重连不打扰。
                                    </p>
                                </div>
                                <Switch v-model="notify.events.machine_offline" label="机器离线与恢复" />
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0">
                                    <div class="text-[13.5px] font-medium">节点下发失败</div>
                                    <p class="sub mt-1 !text-[12.5px]">
                                        Agent 报告无法应用下发的节点配置时推送错误原因。
                                    </p>
                                </div>
                                <Switch v-model="notify.events.sync_failed" label="节点下发失败" />
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0">
                                    <div class="text-[13.5px] font-medium">新订单已支付</div>
                                    <p class="sub mt-1 !text-[12.5px]">支付回调或手动确认收款后推送订单信息。</p>
                                </div>
                                <Switch v-model="notify.events.order_paid" label="新订单已支付" />
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0">
                                    <div class="text-[13.5px] font-medium">新工单与用户回复</div>
                                    <p class="sub mt-1 !text-[12.5px]">用户提交工单或回复工单时推送标题和内容摘要。</p>
                                </div>
                                <Switch v-model="notify.events.ticket_new" label="新工单与用户回复" />
                            </div>
                        </div>
                    </section>
                    <!-- 支付设置一直挂载：顶部「保存设置」也要保存它的站点地址 -->
                    <PaymentSettings v-show="active === 'payment'" ref="paymentSettings" :can-update="canUpdate" />
                </div>
            </div>
        </main>
    </div>
</template>
