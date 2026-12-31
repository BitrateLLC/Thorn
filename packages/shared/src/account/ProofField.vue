<script setup lang="ts">
import { useI18n } from '@thorn/i18n'
import type { Proof } from '@thorn/api/signin'
import FormField from '@thorn/ui/FormField.vue'
import PasswordInput from '../auth/PasswordInput.vue'

/** 添加登录方式、换绑邮箱前确认是本人：输入当前密码，开了两步验证则输入验证码。 */
const model = defineModel<string>({ required: true })
defineProps<{ id: string; kind: Proof; error?: string; autofocus?: boolean }>()
const { t } = useI18n()
</script>

<template>
    <FormField
        v-if="kind === 'code'"
        size="md"
        :label="t('security.totp.confirmCode')"
        :for="id"
        :error="error">
        <input
            :id="id"
            v-model="model"
            type="text"
            autocomplete="one-time-code"
            maxlength="12"
            class="input auth-input num w-full tracking-[0.15em]"
            :data-autofocus="autofocus || undefined"
            placeholder="123456" />
    </FormField>
    <FormField
        v-else-if="kind === 'password'"
        size="md"
        :label="t('security.proof.password')"
        :for="id"
        :hint="t('security.proof.hint')"
        :error="error">
        <PasswordInput :id="id" v-model="model" :autofocus="autofocus" :invalid="!!error" />
    </FormField>
</template>
