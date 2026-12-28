<script setup lang="ts">
import { defineAsyncComponent, onMounted, ref, watch } from 'vue'
import ModuleHeader from '../../layout/ModuleHeader.vue'
import Switch from '@thorn/ui/Switch.vue'
import Select from '@thorn/ui/Select.vue'
import EmailDomainsInput from '../../components/settings/EmailDomainsInput.vue'
import PaymentSettings from '../../components/settings/PaymentSettings.vue'
import SigninSettings from '../../components/settings/SigninSettings.vue'
import TurnstileSettings from '../../components/settings/TurnstileSettings.vue'
// Monaco 体积较大，切到「模板管理」时再按需加载
const TemplateManager = defineAsyncComponent(() => import('../../components/subscriptions/TemplateManager.vue'))
import { useAuth } from '@thorn/shared/useAuth'
import { setSiteName } from '@thorn/i18n/site'
import { useToast } from '@thorn/ui/useToast'
import { systemApi } from '@thorn/api/system'
import type {
    MailSecurity,
    NotificationSettingsReq,
    NotificationSettingsView,
    SiteSettings,
} from '@thorn/api/models'

const { pushToast } = useToast()
const { hasPermission, user } = useAuth()
const canUpdate = hasPermission('system:update')

type SectionId = 'site' | 'security' | 'signin' | 'payment' | 'mail' | 'notify' | 'templates'

const sections: { id: SectionId; label: string; icon: string[] }[] = [
    { id: 'site', label: '站点设置', icon: ['M4 6h16v12H4z', 'M4 9h16'] },
    { id: 'security', label: '安全设置', icon: ['M12 3.5 19 6v5c0 4-2.9 7.3-7 8.5-4.1-1.2-7-4.5-7-8.5V6Z'] },
    { id: 'signin', label: '登录方式', icon: ['M15 3.5h3.5v17H15', 'M10 16.5 14.5 12 10 7.5', 'M14.5 12H4'] },
    { id: 'payment', label: '支付设置', icon: ['M3.5 6.5h17v11h-17z', 'M3.5 10h17', 'M7 14.5h3'] },
    { id: 'mail', label: '邮件设置', icon: ['M3.5 6.5h17v11h-17z', 'm3.5 7 8.5 6 8.5-6'] },
    { id: 'notify', label: '通知设置', icon: ['M6 9a6 6 0 1 1 12 0c0 5 2 6 2 6H4s2-1 2-6Z', 'M10 19a2 2 0 0 0 4 0'] },
    { id: 'templates', label: '模板管理', icon: ['M5 4.5h14v15H5z', 'M8 8h8M8 12h8M8 16h5'] },
]

const active = ref<SectionId>('site')

/** 站点与安全设置；读取成功前为空，避免把默认值当成已保存的设置存回去 */
const site = ref<SiteSettings | null>(null)

async function loadSite() {
    try {
        site.value = await systemApi.getSite()
    } catch (err) {
        pushToast('error', `读取站点设置失败：${errorText(err)}`)
    }
}

onMounted(() => {
    // 旧版把站点设置只存在浏览器里，从未生效过
    localStorage.removeItem('thorn-settings')
    void loadSite()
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
        idc_problem: true,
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
const signinSettings = ref<InstanceType<typeof SigninSettings> | null>(null)
const turnstileSettings = ref<InstanceType<typeof TurnstileSettings> | null>(null)

const saving = ref(false)
async function save() {
    saving.value = true
    try {
        if (site.value) {
            site.value = await systemApi.updateSite(site.value)
            setSiteName(site.value.site_name)
            if (user.value) user.value.sub_base = site.value.sub_base
        }
        applyNotify(await systemApi.updateNotifications(notify.value))
        await paymentSettings.value?.save()
        await signinSettings.value?.save()
        await turnstileSettings.value?.save()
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
        <ModuleHeader title="系统设置" />

        <main class="page-shell flex flex-1 flex-col pt-4 pb-5">
            <div class="flex flex-1 flex-col gap-4 lg:flex-row lg:items-start">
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
                <div
                    ref="scrollBox"
                    class="flex w-full min-w-0 flex-1 flex-col gap-4"
                    :class="active === 'templates' ? 'lg:self-stretch' : 'lg:max-w-2xl'">
                    <!-- 模板管理有自己的标题和保存按钮 -->
                    <div
                        v-if="active !== 'templates'"
                        class="panel flex min-h-14 items-center justify-between gap-4 px-5 py-3">
                        <h2 class="text-[16px] font-semibold">{{ sections.find((s) => s.id === active)?.label }}</h2>
                        <button
                            v-if="canUpdate"
                            type="button"
                            class="btn btn-primary btn-sm h-8 min-h-8 px-3.5 text-[12px]"
                            :disabled="saving"
                            @click="save">
                            保存设置
                        </button>
                    </div>

                    <!-- 站点设置 -->
                    <section v-if="active === 'site'" class="flex flex-col gap-4">
                        <div v-if="site" class="panel divide-y divide-base-300/60">
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">站点名称</label>
                                <input
                                    v-model="site.site_name"
                                    type="text"
                                    maxlength="40"
                                    class="input input-sm w-full sm:max-w-md"
                                    placeholder="Thorn" />
                            </div>
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">订阅域名</label>
                                <input
                                    v-model="site.sub_base"
                                    type="url"
                                    class="input input-sm num w-full sm:max-w-md"
                                    placeholder="https://sub.example.com" />
                            </div>
                        </div>
                    </section>

                    <!-- 安全设置 -->
                    <section v-else-if="active === 'security'" class="flex flex-col gap-4">
                        <div v-if="site" class="panel divide-y divide-base-300/60">
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">多久不用后退出登录</label>
                                <Select v-model="site.session_days" :options="sessionOptions" class="w-40" />
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0 text-[13.5px] font-medium">登录失败锁定</div>
                                <Switch v-model="site.login_lock" label="登录失败锁定" />
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0 text-[13.5px] font-medium">开放自助注册</div>
                                <Switch v-model="site.register_open" label="开放自助注册" />
                            </div>
                            <div v-if="site.register_open" class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case" for="register-domains">
                                    注册邮箱白名单
                                </label>
                                <EmailDomainsInput
                                    id="register-domains"
                                    v-model="site.register_email_domains"
                                    :disabled="!canUpdate" />
                            </div>
                        </div>
                    </section>

                    <!-- 邮件设置 -->
                    <section v-else-if="active === 'mail'" class="flex flex-col gap-4">
                        <div class="panel divide-y divide-base-300/60">
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0 text-[13.5px] font-medium">启用邮件发送</div>
                                <Switch v-model="notify.mail.enabled" label="启用邮件发送" />
                            </div>
                            <div class="grid grid-cols-1 gap-4 px-5 py-4 sm:grid-cols-[minmax(0,1fr)_6rem_12rem]">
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
                                        :placeholder="passwordSet ? '已保存，留空则不修改（改了服务器需重填）' : ''" />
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
                                        placeholder="留空则用站点名称" />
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
                            </div>
                        </div>
                        <div class="panel divide-y divide-base-300/60">
                            <div class="px-5 py-3.5">
                                <h3 class="text-[14px] font-semibold">邮件用途</h3>
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0 text-[13.5px] font-medium">注册时验证邮箱</div>
                                <Switch v-model="notify.mail.verify_register" label="注册时验证邮箱" />
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0 text-[13.5px] font-medium">工单回复通知</div>
                                <Switch v-model="notify.events.ticket_reply" label="工单回复通知" />
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0 text-[13.5px] font-medium">订阅、云主机到期提醒</div>
                                <Switch v-model="notify.events.expiry_reminder" label="订阅、云主机到期提醒" />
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
                    <section v-else-if="active === 'notify'" class="flex flex-col gap-4">
                        <div class="panel divide-y divide-base-300/60">
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0 text-[13.5px] font-medium">启用 Telegram 通知</div>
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
                                        :placeholder="tokenSet ? '已保存，留空则不修改（改了 API 地址需重填）' : '123456:ABC-DEF...'" />
                                </div>
                                <div>
                                    <label class="field-label !text-[13px] !normal-case">Chat ID</label>
                                    <input
                                        v-model="notify.telegram.chat_id"
                                        type="text"
                                        class="input input-sm num w-full"
                                        placeholder="-1001234567890" />
                                </div>
                            </div>
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">API 地址（可选）</label>
                                <input
                                    v-model="notify.telegram.api_base"
                                    type="url"
                                    class="input input-sm num w-full sm:max-w-md"
                                    placeholder="https://api.telegram.org" />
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
                            </div>
                        </div>
                        <div class="panel divide-y divide-base-300/60">
                            <div class="px-5 py-3.5">
                                <h3 class="text-[14px] font-semibold">推送哪些事件</h3>
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0 text-[13.5px] font-medium">机器、集群离线与恢复</div>
                                <Switch v-model="notify.events.machine_offline" label="机器、集群离线与恢复" />
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0 text-[13.5px] font-medium">节点下发失败</div>
                                <Switch v-model="notify.events.sync_failed" label="节点下发失败" />
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0 text-[13.5px] font-medium">云主机开通或操作失败</div>
                                <Switch v-model="notify.events.idc_problem" label="云主机开通或操作失败" />
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0 text-[13.5px] font-medium">新订单已支付</div>
                                <Switch v-model="notify.events.order_paid" label="新订单已支付" />
                            </div>
                            <div class="flex items-center justify-between gap-4 px-5 py-4">
                                <div class="min-w-0 text-[13.5px] font-medium">新工单与用户回复</div>
                                <Switch v-model="notify.events.ticket_new" label="新工单与用户回复" />
                            </div>
                        </div>
                    </section>
                    <!-- 支付和登录设置一直挂载：「保存设置」也要保存它们的地址和开关 -->
                    <TurnstileSettings
                        v-show="active === 'security'"
                        ref="turnstileSettings"
                        :can-update="canUpdate" />
                    <PaymentSettings v-show="active === 'payment'" ref="paymentSettings" :can-update="canUpdate" />
                    <SigninSettings v-show="active === 'signin'" ref="signinSettings" :can-update="canUpdate" />
                </div>
            </div>
        </main>
    </div>
</template>
