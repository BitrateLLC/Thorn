<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from '../../i18n'
import { authApi } from '../../shared/api/modules/auth'
import { loadTurnstile, provideCaptcha } from '../../shared/turnstile'

/**
 * Cloudflare 人机验证框。
 * 登录页直接放上即可：自己读站点设置，没开启就什么都不显示，结果由 captchaHeaders 带进请求。
 * 传了 siteKey 时只用这个 Key，结果由父组件调用 take 取（后台设置里试新 Key 用）。
 */
const props = defineProps<{ siteKey?: string }>()

const { t, locale } = useI18n()

/** 还没点或还在自动验证时，提交后最多等这么久 */
const WAIT_MS = 15_000

const key = ref(props.siteKey ?? '')
const box = ref<HTMLElement | null>(null)
const token = ref('')
/** solving：自动验证中；interactive：等用户点击；failed：加载或验证出错 */
const phase = ref<'solving' | 'interactive' | 'failed'>('solving')
let widgetId: string | undefined
let gone = false

function restart() {
    token.value = ''
    phase.value = 'solving'
}

async function render() {
    if (!key.value) return
    try {
        const turnstile = await loadTurnstile()
        await nextTick()
        if (gone || !box.value) return
        if (widgetId) turnstile.remove(widgetId)
        restart()
        widgetId = turnstile.render(box.value, {
            sitekey: key.value,
            size: 'flexible',
            theme: document.documentElement.getAttribute('data-theme') === 'thorn-light' ? 'light' : 'dark',
            language: locale.value === 'zh' ? 'zh-cn' : 'en',
            callback: (value: string) => {
                token.value = value
                phase.value = 'solving' // 出错后会自动重试，成功就收起提示
            },
            'before-interactive-callback': () => {
                phase.value = 'interactive'
            },
            'after-interactive-callback': () => {
                phase.value = 'solving'
            },
            // 过期后组件会自己重新验证
            'expired-callback': restart,
            'error-callback': () => {
                phase.value = 'failed'
            },
        })
    } catch {
        phase.value = 'failed'
    }
}

/** 等到有结果、需要用户操作、出错或超时 */
function settled(): Promise<void> {
    return new Promise((resolve) => {
        const timer = window.setTimeout(done, WAIT_MS)
        const stop = watch([token, phase], () => {
            if (token.value || phase.value !== 'solving') done()
        })
        function done() {
            window.clearTimeout(timer)
            stop()
            resolve()
        }
    })
}

const ready = (async () => {
    if (props.siteKey !== undefined) return
    try {
        key.value = (await authApi.getConfig()).turnstile_site_key
    } catch {
        key.value = '' // 读不到时照常提交，由服务端决定
    }
})()

/** 取走这次的结果。每个结果只能用一次，所以马上开始下一次验证 */
async function take(): Promise<string> {
    await ready
    if (!key.value) return ''
    if (!token.value && phase.value === 'solving') await settled()
    if (!token.value) throw new Error(t(phase.value === 'failed' ? 'auth.captcha.failed' : 'auth.captcha.pending'))
    const value = token.value
    restart()
    if (widgetId) (await loadTurnstile()).reset(widgetId)
    return value
}
defineExpose({ take })

const withdraw = props.siteKey === undefined ? provideCaptcha(take) : null

onMounted(async () => {
    await ready
    await render()
})
watch(locale, render)
onBeforeUnmount(() => {
    gone = true
    withdraw?.()
    if (widgetId) void loadTurnstile().then((turnstile) => turnstile.remove(widgetId!))
})
</script>

<template>
    <div v-if="key">
        <div ref="box" class="min-h-[65px]" />
        <p v-if="phase === 'failed'" class="mt-1 text-[12.5px] text-error">{{ t('auth.captcha.failed') }}</p>
    </div>
</template>
