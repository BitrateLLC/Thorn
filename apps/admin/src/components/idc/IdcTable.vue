<script setup lang="ts">
/** IDC 管理的列表外壳：表头、空状态、读取中 */
defineProps<{ columns: string[]; ready: boolean; empty: boolean; emptyText: string }>()
</script>

<template>
    <section class="panel overflow-hidden">
        <slot name="toolbar" />
        <div v-if="!ready" class="flex justify-center py-14">
            <span class="loading loading-spinner loading-sm text-base-content/40" />
        </div>
        <div v-else-if="empty" class="py-14 text-center text-[13px] text-base-content/55">{{ emptyText }}</div>
        <div v-else class="overflow-x-auto">
            <table class="table table-sm w-full text-[13px]">
                <thead>
                    <tr class="border-b border-base-300/60 text-[12px] text-base-content/60">
                        <th v-for="(c, i) in columns" :key="i" class="whitespace-nowrap" :class="c === '操作' && 'text-right'">
                            {{ c }}
                        </th>
                    </tr>
                </thead>
                <tbody>
                    <slot />
                </tbody>
            </table>
        </div>
        <slot name="footer" />
    </section>
</template>
