<script setup lang="ts">
/** 密码输入框：内置显示 / 隐藏切换和大写锁定提示。 */
import { ref } from 'vue'
import { useI18n } from '@thorn/i18n'

const model = defineModel<string>({ required: true })

withDefaults(
    defineProps<{
        id: string
        autocomplete?: 'current-password' | 'new-password'
        placeholder?: string
        invalid?: boolean
        /** 所在弹窗打开时聚焦这个输入框 */
        autofocus?: boolean
    }>(),
    { autocomplete: 'current-password', placeholder: undefined, invalid: false, autofocus: false },
)

const { t } = useI18n()
const visible = ref(false)
const capsLock = ref(false)

function syncCapsLock(e: KeyboardEvent) {
    capsLock.value = e.getModifierState?.('CapsLock') ?? false
}
</script>

<template>
    <div>
        <div class="relative">
            <input
                :id="id"
                v-model="model"
                :type="visible ? 'text' : 'password'"
                :autocomplete="autocomplete"
                :placeholder="placeholder"
                :aria-invalid="invalid || undefined"
                :data-autofocus="autofocus || undefined"
                class="input auth-input w-full pr-10"
                :class="invalid && 'border-error/70'"
                @keydown="syncCapsLock"
                @keyup="syncCapsLock"
                @blur="capsLock = false" />
            <button
                type="button"
                class="absolute top-1/2 right-1.5 flex h-7 w-7 -translate-y-1/2 items-center justify-center rounded-md text-base-content/45 transition-colors hover:bg-base-content/[0.06] hover:text-base-content"
                :aria-label="t(visible ? 'auth.hidePassword' : 'auth.showPassword')"
                :aria-pressed="visible"
                @click="visible = !visible">
                <svg
                    viewBox="0 0 24 24"
                    class="h-4 w-4"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.7"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    aria-hidden="true">
                    <path d="M2.5 12s3.5-6.5 9.5-6.5 9.5 6.5 9.5 6.5-3.5 6.5-9.5 6.5S2.5 12 2.5 12Z" />
                    <circle cx="12" cy="12" r="2.8" />
                    <path v-if="visible" d="M4 4l16 16" />
                </svg>
            </button>
        </div>
        <p v-if="capsLock" class="mt-1 flex items-center gap-1 text-[11px] text-warning" aria-live="polite">
            <svg
                viewBox="0 0 24 24"
                class="h-3.5 w-3.5"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                aria-hidden="true">
                <path d="M12 4 4 12h4v4h8v-4h4z" stroke-linejoin="round" />
                <path d="M8 20h8" stroke-linecap="round" />
            </svg>
            {{ t('auth.capsLock') }}
        </p>
    </div>
</template>
