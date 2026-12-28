<script setup lang="ts">
import type { IdcSize } from '@thorn/api/models'
import FormField from '@thorn/ui/FormField.vue'
import NumberInput from '@thorn/ui/NumberInput.vue'

/** 云主机的配置：CPU、内存、硬盘、带宽、流量、快照 */
const size = defineModel<IdcSize>({ required: true })
withDefaults(defineProps<{ minDisk?: number }>(), { minDisk: 1 })
</script>

<template>
    <div class="grid grid-cols-2 gap-3.5 sm:grid-cols-3">
        <FormField label="CPU" for="size-cores" required>
            <NumberInput id="size-cores" v-model="size.cores" :min="1" :max="512" unit="核" />
        </FormField>
        <FormField label="内存" for="size-memory" required>
            <NumberInput
                id="size-memory"
                :model-value="size.memory_mb / 1024"
                :min="0.125"
                step="any"
                unit="GB"
                @update:model-value="size.memory_mb = Math.round(($event ?? 0) * 1024)" />
        </FormField>
        <FormField label="硬盘" for="size-disk" required>
            <NumberInput id="size-disk" v-model="size.disk_gb" :min="minDisk" unit="GB" />
        </FormField>
        <FormField label="带宽" for="size-rate">
            <NumberInput id="size-rate" v-model="size.rate_mbps" :min="1" optional unit="Mbps" />
        </FormField>
        <FormField label="每月流量" for="size-traffic">
            <NumberInput id="size-traffic" v-model="size.traffic_gb" :min="1" optional unit="GB" />
        </FormField>
        <FormField label="快照数量" for="size-snapshots" required>
            <NumberInput id="size-snapshots" v-model="size.snapshot_limit" :max="50" unit="个" />
        </FormField>
    </div>
</template>
