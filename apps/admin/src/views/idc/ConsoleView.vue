<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { idcApi } from '@thorn/api/idc'
import ServerConsole from '@thorn/shared/servers/ServerConsole.vue'

/** 在新标签页里打开的控制台 */
const props = defineProps<{ id: string }>()
const name = ref('')
onMounted(async () => {
    try {
        name.value = (await idcApi.instances()).find((s) => s.id === props.id)?.name ?? ''
    } catch {
        // 只是名字，读不到就算了
    }
})
</script>

<template>
    <ServerConsole :name="name" :connect="() => idcApi.console(id)" />
</template>
