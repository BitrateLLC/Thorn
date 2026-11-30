<script setup lang="ts">
import type { SyncLogView } from '../../shared/api/models'
import { formatTimestamp } from '../../shared/utils/format'

defineProps<{
    logs: SyncLogView[]
}>()

function eventMeta(eventType: string): { dot: string; text: string } {
    switch (eventType) {
        case 'connected':
        case 'hello':
            return { dot: 'dot-live', text: 'text-base-content/80' }
        case 'sync_nodes':
        case 'update_users':
            return { dot: 'bg-primary', text: 'text-base-content/80' }
        case 'force_report':
            return { dot: 'bg-info', text: 'text-base-content/80' }
        case 'disconnected':
            return { dot: 'dot-warn', text: 'text-base-content/65' }
        case 'auth_failed':
            return { dot: 'dot-error', text: 'text-error' }
        default:
            return { dot: '', text: 'text-base-content/60' }
    }
}
</script>

<template>
    <div v-if="logs.length === 0" class="flex flex-col items-center px-6 py-16 text-center">
        <span class="dot dot-live opacity-40" />
        <p class="mt-3 text-[13px] text-base-content/75">暂无下发与连接事件</p>
        <p class="sub mt-1">Agent 连接、sync_nodes 下发与状态上报都会记录在这里。</p>
    </div>

    <div v-else class="overflow-x-auto">
        <table class="w-full border-collapse text-[12px]">
            <thead class="bg-base-content/[0.035]">
                <tr>
                    <th class="th pl-4">时间</th>
                    <th class="th">机器</th>
                    <th class="th">事件</th>
                    <th class="th">Revision</th>
                    <th class="th pr-4">详情</th>
                </tr>
            </thead>
            <tbody>
                <tr
                    v-for="item in logs"
                    :key="item.id"
                    class="border-b border-base-300/40 transition-colors last:border-0 hover:bg-base-content/[0.05]">
                    <td class="td num pl-4 whitespace-nowrap text-[11px] text-base-content/70">
                        {{ formatTimestamp(item.created_at) }}
                    </td>
                    <td class="td">
                        <span class="num text-[11px] text-base-content/70">{{ item.machine_id }}</span>
                    </td>
                    <td class="td">
                        <div class="flex items-center gap-1.5 whitespace-nowrap">
                            <span class="dot" :class="eventMeta(item.event_type).dot" />
                            <span class="num text-[11px]" :class="eventMeta(item.event_type).text">
                                {{ item.event_type }}
                            </span>
                        </div>
                    </td>
                    <td class="td num text-[11px] text-base-content/70">
                        {{ item.revision !== null ? `#${item.revision}` : '—' }}
                    </td>
                    <td class="td pr-4 text-[11.5px] text-base-content/60">{{ item.detail }}</td>
                </tr>
            </tbody>
        </table>
    </div>
</template>
