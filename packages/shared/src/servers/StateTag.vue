<script setup lang="ts">
import { computed } from 'vue'
import type { IdcInstanceView } from '@thorn/api/models'
import { TONE_CLASS, busyText, stateOf } from '../utils/server'

/** 云主机的状态；有操作在执行时转圈 */
const props = defineProps<{ server: IdcInstanceView }>()
const state = computed(() => stateOf(props.server))
const working = computed(() => Boolean(busyText(props.server)) || ['waiting', 'creating'].includes(props.server.status))
</script>

<template>
    <span
        class="inline-flex shrink-0 items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[12px] font-medium whitespace-nowrap"
        :class="TONE_CLASS[state.tone]">
        <span v-if="working" class="loading loading-spinner h-3 w-3" aria-hidden="true" />
        {{ state.label }}
    </span>
</template>
