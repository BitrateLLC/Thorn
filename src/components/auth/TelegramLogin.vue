<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'

/**
 * Telegram 官方登录按钮（https://core.telegram.org/widgets/login）。
 * 用户在 Telegram 里确认后，按钮把签名过的用户数据交给 auth 事件；验签在服务端。
 * 机器人要先用 @BotFather 的 /setdomain 绑定面板域名，否则按钮会提示域名无效。
 */
const props = defineProps<{ bot: string }>()
const emit = defineEmits<{ (e: 'auth', data: Record<string, unknown>): void }>()

const box = ref<HTMLElement | null>(null)
const callback = `__thornTelegramAuth_${Math.random().toString(36).slice(2)}`

onMounted(() => {
    ;(window as unknown as Record<string, unknown>)[callback] = (user: Record<string, unknown>) => emit('auth', user)
    const script = document.createElement('script')
    script.async = true
    script.src = 'https://telegram.org/js/telegram-widget.js?22'
    script.setAttribute('data-telegram-login', props.bot)
    script.setAttribute('data-size', 'large')
    script.setAttribute('data-radius', '10')
    script.setAttribute('data-request-access', 'write')
    script.setAttribute('data-onauth', `${callback}(user)`)
    box.value?.appendChild(script)
})

onBeforeUnmount(() => {
    delete (window as unknown as Record<string, unknown>)[callback]
})
</script>

<template>
    <div ref="box" class="flex min-h-10 justify-center" />
</template>
