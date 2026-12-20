<script setup lang="ts">
import { computed, ref } from 'vue'
import ModalShell from '../layout/ModalShell.vue'
import type { MachineView } from '../../shared/api/models'
import { useAuth } from '../../composables/useAuth'

/** 按钮级权限 */
const { hasPermission: can } = useAuth()

const props = defineProps<{
    open: boolean
    machine: MachineView | null
}>()

const emit = defineEmits<{
    (e: 'close'): void
    (e: 'rotateToken', machine: MachineView): void
}>()

const copiedKey = ref<string | null>(null)

/** 没有编辑权限时面板不下发 Token，用占位符代替 */
const tokenHidden = computed(() => !!props.machine && !props.machine.token)
const token = computed(() => props.machine?.token || '<TOKEN>')
const customPanelHost = ref('')

const wsUrl = computed(() => {
    const hostInput = customPanelHost.value.trim()
    if (hostInput) {
        if (hostInput.startsWith('ws://') || hostInput.startsWith('wss://')) {
            return hostInput.endsWith('/api/v1/agent/ws')
                ? hostInput
                : `${hostInput.replace(/\/+$/, '')}/api/v1/agent/ws`
        }
        const proto = window.location.protocol === 'https:' ? 'wss' : 'ws'
        return `${proto}://${hostInput.replace(/\/+$/, '')}/api/v1/agent/ws`
    }
    const proto = window.location.protocol === 'https:' ? 'wss' : 'ws'
    return `${proto}://${window.location.host}/api/v1/agent/ws`
})

const agentJson = computed(() => {
    if (!props.machine) return ''
    return JSON.stringify(
        {
            panel_url: wsUrl.value,
            machine_id: props.machine.machine_id,
            token: token.value,
            report_interval_secs: 15,
            snapshot_path: './snapshot.json',
            ca_cert_path: null,
            insecure_skip_verify: false,
        },
        null,
        2,
    )
})

const cliDirectCommand = computed(() => {
    if (!props.machine) return ''
    return `rose run -m agent --panel "${wsUrl.value}" --machine-id "${props.machine.machine_id}" --token "${token.value}"`
})

const installCommand = computed(() => {
    if (!props.machine) return ''
    return `curl -fsSL https://raw.githubusercontent.com/BitrateLLC/Rose/main/install.sh | sudo bash -s -- \\
  --mode agent \\
  --panel-url "${wsUrl.value}" \\
  --machine-id "${props.machine.machine_id}" \\
  --token "${token.value}"`
})

async function copyText(key: string, text: string) {
    try {
        await navigator.clipboard.writeText(text)
        copiedKey.value = key
        setTimeout(() => {
            if (copiedKey.value === key) copiedKey.value = null
        }, 1800)
    } catch {
        // ignore
    }
}
</script>

<template>
    <ModalShell
        :open="open"
        :title="machine ? `接入配置 · ${machine.name}` : '接入配置'"
        :subtitle="machine ? `${machine.machine_id} · Agent 主动发起 WebSocket 长连接` : ''"
        width="max-w-3xl"
        body-class="px-5 py-4 flex flex-col gap-4"
        @close="emit('close')">
        <template #head-actions>
            <span
                v-if="machine"
                class="flex items-center gap-1.5 rounded-md bg-base-300/50 px-2 py-1 text-[11px]"
                :class="machine.online ? 'text-success' : 'text-error'">
                <span class="dot" :class="machine.online ? 'dot-live' : 'dot-error'" />
                {{ machine.online ? '在线' : '等待连接' }}
            </span>
        </template>

        <p v-if="tokenHidden" class="rounded-md bg-warning/10 px-3 py-2 text-[12px] text-warning">
            你没有编辑这台机器的权限，看不到它的 Token，下面用 &lt;TOKEN&gt; 代替。
        </p>

        <div>
            <label class="field-label" for="panel-host">面板地址（可选覆盖）</label>
            <input
                id="panel-host"
                v-model="customPanelHost"
                type="text"
                class="input input-sm num w-full text-[11.5px]"
                :placeholder="wsUrl" />
            <p class="sub mt-1">默认取当前访问地址；Agent 走公网或内网时在此填写实际可达的地址。</p>
        </div>

        <!-- 01 agent.json -->
        <section class="code-surface overflow-hidden">
            <div class="flex items-center justify-between gap-2 border-b border-base-300/70 px-3 py-1.5">
                <span class="micro">01 · agent.json</span>
                <div class="flex items-center gap-0.5">
                    <button v-if="can('machines:update')" class="act" @click="machine && emit('rotateToken', machine)">
                        轮换 Token
                    </button>
                    <button class="act !text-primary" @click="copyText('json', agentJson)">
                        {{ copiedKey === 'json' ? '已复制' : '复制' }}
                    </button>
                </div>
            </div>
            <pre
                class="max-h-52 overflow-auto p-3 text-[11.5px] leading-relaxed"><code class="num">{{ agentJson }}</code></pre>
        </section>

        <!-- 02 启动命令 -->
        <section class="code-surface overflow-hidden">
            <div class="flex items-center justify-between gap-2 border-b border-base-300/70 px-3 py-1.5">
                <span class="micro">02 · 启动命令</span>
                <button class="act !text-primary" @click="copyText('cli', cliDirectCommand)">
                    {{ copiedKey === 'cli' ? '已复制' : '复制直连命令' }}
                </button>
            </div>
            <pre class="overflow-auto p-3 text-[11.5px] leading-relaxed"><code class="num"># 方式 A：命令行参数直连
{{ cliDirectCommand }}

# 方式 B：读取 agent.json
rose check -m agent -c agent.json
rose run -m agent -c agent.json</code></pre>
        </section>

        <!-- 03 安装脚本 -->
        <section class="code-surface overflow-hidden">
            <div class="flex items-center justify-between gap-2 border-b border-base-300/70 px-3 py-1.5">
                <span class="micro">03 · Linux 一键安装</span>
                <button class="act !text-primary" @click="copyText('install', installCommand)">
                    {{ copiedKey === 'install' ? '已复制' : '复制' }}
                </button>
            </div>
            <pre
                class="overflow-auto p-3 text-[11.5px] leading-relaxed"><code class="num">{{ installCommand }}</code></pre>
        </section>

        <template #footer>
            <button class="btn btn-sm h-8 min-h-8 px-3.5 text-[12px] font-normal" @click="emit('close')">关闭</button>
        </template>
    </ModalShell>
</template>
