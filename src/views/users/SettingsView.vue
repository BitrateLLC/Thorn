<script setup lang="ts">
import { defineAsyncComponent, onMounted, ref, watch } from 'vue'
import ModuleHeader from '../../components/layout/ModuleHeader.vue'
import Switch from '../../components/ui/Switch.vue'
import Select from '../../components/ui/Select.vue'
// Monaco 体积较大，切到「模板管理」时再按需加载
const TemplateManager = defineAsyncComponent(() => import('../../components/subscriptions/TemplateManager.vue'))
import { useAuth } from '../../composables/useAuth'
import { useToast } from '../../composables/useToast'

const { pushToast } = useToast()
const { hasPermission } = useAuth()
const canUpdate = hasPermission('system:update')

type SectionId = 'site' | 'security' | 'subscription' | 'nodes' | 'mail' | 'notify' | 'templates'

const sections: { id: SectionId; label: string; icon: string[] }[] = [
    { id: 'site', label: '站点设置', icon: ['M4 6h16v12H4z', 'M4 9h16'] },
    { id: 'security', label: '安全设置', icon: ['M12 3.5 19 6v5c0 4-2.9 7.3-7 8.5-4.1-1.2-7-4.5-7-8.5V6Z'] },
    { id: 'subscription', label: '订阅设置', icon: ['M4 7h16M4 12h10M4 17h6', 'M16 15l3 3 3-3'] },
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

/** 设置数据：先落 localStorage，接口就绪后替换为 API */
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
    smtp_host: '',
    smtp_port: 465,
    smtp_user: '',
    smtp_pass: '',
    smtp_from: '',
    tg_token: '',
    tg_chat_id: '',
}
type Settings = typeof defaults

const form = ref<Settings>({ ...defaults })

onMounted(() => {
    try {
        const raw = localStorage.getItem(STORAGE_KEY)
        if (raw) form.value = { ...defaults, ...JSON.parse(raw) }
    } catch {
        /* ignore */
    }
})

function save() {
    try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(form.value))
        pushToast('success', '系统设置已保存')
    } catch (err) {
        pushToast('error', `保存失败: ${err instanceof Error ? err.message : String(err)}`)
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
                            <p class="sub mt-1 !text-[12.5px]">用于发送验证码、订阅到期提醒等通知。</p>
                        </div>
                        <div class="panel divide-y divide-base-300/60">
                            <div class="grid grid-cols-1 gap-4 px-5 py-4 sm:grid-cols-3">
                                <div class="sm:col-span-2">
                                    <label class="field-label !text-[13px] !normal-case">SMTP 主机</label>
                                    <input
                                        v-model="form.smtp_host"
                                        type="text"
                                        class="input input-sm num w-full"
                                        placeholder="smtp.example.com" />
                                </div>
                                <div>
                                    <label class="field-label !text-[13px] !normal-case">端口</label>
                                    <input
                                        v-model.number="form.smtp_port"
                                        type="number"
                                        class="input input-sm num w-full" />
                                </div>
                            </div>
                            <div class="grid grid-cols-1 gap-4 px-5 py-4 sm:grid-cols-2">
                                <div>
                                    <label class="field-label !text-[13px] !normal-case">用户名</label>
                                    <input v-model="form.smtp_user" type="text" class="input input-sm w-full" />
                                </div>
                                <div>
                                    <label class="field-label !text-[13px] !normal-case">密码 / 授权码</label>
                                    <input v-model="form.smtp_pass" type="password" class="input input-sm w-full" />
                                </div>
                            </div>
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">发件人地址</label>
                                <input
                                    v-model="form.smtp_from"
                                    type="email"
                                    class="input input-sm num w-full"
                                    placeholder="noreply@example.com" />
                            </div>
                        </div>
                    </section>

                    <!-- 模板管理 -->
                    <TemplateManager v-else-if="active === 'templates'" />

                    <!-- 通知设置 -->
                    <section v-else class="flex flex-col gap-5">
                        <div class="panel p-5">
                            <h2 class="text-[16px] font-semibold">通知设置</h2>
                            <p class="sub mt-1 !text-[12.5px]">Telegram 机器人推送节点异常与订阅提醒。</p>
                        </div>
                        <div class="panel divide-y divide-base-300/60">
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">Bot Token</label>
                                <input
                                    v-model="form.tg_token"
                                    type="password"
                                    class="input input-sm num w-full"
                                    placeholder="123456:ABC-DEF..." />
                            </div>
                            <div class="px-5 py-4">
                                <label class="field-label !text-[13px] !normal-case">Chat ID</label>
                                <input
                                    v-model="form.tg_chat_id"
                                    type="text"
                                    class="input input-sm num w-full"
                                    placeholder="-1001234567890" />
                                <p class="sub mt-1.5 !text-[12.5px]">群组或频道的 Chat ID，用于接收通知。</p>
                            </div>
                        </div>
                    </section>
                </div>
            </div>
        </main>
    </div>
</template>
