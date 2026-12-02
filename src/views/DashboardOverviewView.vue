<script setup lang="ts">
import ModulePlaceholder from '../components/layout/ModulePlaceholder.vue'
import { findModule } from '../shared/constants/modules'

const module = findModule('dashboard')!
</script>

<template>
    <ModulePlaceholder :module="module" missing="仪表盘还没有接入数据源：全局概览与关键指标待后续接入。" />
</template>
