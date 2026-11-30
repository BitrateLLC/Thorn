<script setup lang="ts">
import ModulePlaceholder from '../components/layout/ModulePlaceholder.vue'
import { findModule } from '../shared/constants/modules'

const module = findModule('gateway')!
</script>

<template>
    <ModulePlaceholder :module="module" missing="AI 网关还没有接入数据源：模型路由、密钥与用量都还没有对应接口。" />
</template>
