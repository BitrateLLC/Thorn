<script setup lang="ts">
import { computed } from 'vue'
import type { UserView } from '../../shared/api/models'
import type { IdentityView, UserSigninView } from '../../shared/api/modules/signin'
import ProviderIcon from '../auth/ProviderIcon.vue'

/** 编辑用户弹窗里的只读信息：两步验证、Passkey、绑定的第三方账户和登录时间 */
const props = defineProps<{ user: UserView; signin: UserSigninView }>()

const formatTime = (secs: number | null) =>
    secs ? new Date(secs * 1000).toLocaleString('zh-CN', { hour12: false, dateStyle: 'short', timeStyle: 'short' }) : ''

const facts = computed(() => [
    {
        label: '两步验证',
        value: props.signin.totp_enabled ? '已启用' : '未启用',
        on: props.signin.totp_enabled,
    },
    {
        label: 'Passkey',
        value: props.signin.passkeys > 0 ? `${props.signin.passkeys} 个` : '未添加',
        on: props.signin.passkeys > 0,
    },
    { label: '注册时间', value: formatTime(props.user.created_at), on: true },
    {
        label: '最近登录',
        value: formatTime(props.user.last_login_at) || '从未登录',
        on: props.user.last_login_at !== null,
        title: props.user.last_login_ip ?? undefined,
    },
])

/** 登录方式被管理员删掉后就没有名称了，显示它的代码 */
const providerName = (i: IdentityView) => i.provider_name || i.provider
</script>

<template>
    <dl class="grid grid-cols-2 gap-x-3 gap-y-3.5 border-t border-base-300/60 pt-3.5 sm:grid-cols-4">
        <div v-for="f in facts" :key="f.label" class="min-w-0">
            <dt class="field-label">{{ f.label }}</dt>
            <dd class="num text-[13px]" :class="!f.on && 'text-base-content/45'" :title="f.title">{{ f.value }}</dd>
        </div>
        <div class="col-span-full min-w-0">
            <dt class="field-label">绑定账户</dt>
            <dd v-if="signin.identities.length === 0" class="text-[13px] text-base-content/45">未绑定</dd>
            <dd v-else class="flex flex-col gap-2">
                <div v-for="i in signin.identities" :key="i.id" class="flex min-w-0 items-center gap-2 text-[13px]">
                    <ProviderIcon :kind="i.kind" />
                    <span class="shrink-0">{{ providerName(i) }}</span>
                    <span class="truncate text-base-content/55">
                        {{ [i.display_name, i.email].filter(Boolean).join(' · ') }}
                    </span>
                </div>
            </dd>
        </div>
    </dl>
</template>
