<script setup lang="ts">
import ModulePlaceholder from '../components/layout/ModulePlaceholder.vue'
import { findModule } from '../shared/constants/modules'

const module = findModule('idc')!
</script>

<template>
    <ModulePlaceholder :module="module" missing="IDC 模块还没有接入数据源：机柜、带宽与上架资源都还没有对应接口。" />
</template>
