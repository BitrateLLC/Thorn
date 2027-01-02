<script setup lang="ts">
import FormField from '@thorn/ui/FormField.vue'
import type { AllowedAddress } from '../../utils/allowedAddresses'

const props = defineProps<{
    /** 机器自己的公网地址，添加时先填上还没写过的那个 */
    suggestions: string[]
}>()
const rows = defineModel<AllowedAddress[]>({ required: true })

function add() {
    const host = props.suggestions.find((ip) => !rows.value.some((row) => row.host === ip)) ?? ''
    rows.value.push({ host, port: 443 })
}
</script>

<template>
    <FormField label="允许用户访问的本机地址">
        <ul v-if="rows.length" class="mb-2 flex flex-col gap-2">
            <li v-for="(row, i) in rows" :key="i" class="flex items-center gap-1.5">
                <input
                    v-model="row.host"
                    type="text"
                    class="input input-sm num min-w-0 flex-1"
                    aria-label="IP 地址"
                    placeholder="IP 地址"
                    required />
                <input
                    v-model="row.port"
                    type="number"
                    min="1"
                    max="65535"
                    class="input input-sm num w-22"
                    aria-label="端口"
                    placeholder="端口"
                    required />
                <button
                    type="button"
                    class="flex h-7 w-7 shrink-0 items-center justify-center rounded-md text-base-content/45 transition-colors hover:bg-error/10 hover:text-error"
                    aria-label="删除这个地址"
                    @click="rows.splice(i, 1)">
                    <svg
                        viewBox="0 0 24 24"
                        class="h-3.5 w-3.5"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="2"
                        stroke-linecap="round"
                        aria-hidden="true">
                        <path d="M6 6l12 12M18 6 6 18" />
                    </svg>
                </button>
            </li>
        </ul>
        <button
            type="button"
            class="h-8 rounded-md border border-dashed border-base-content/25 px-3 text-[12.5px] text-base-content/70 transition-colors hover:border-primary/50 hover:text-primary"
            @click="add">
            + 添加地址
        </button>
    </FormField>
</template>
