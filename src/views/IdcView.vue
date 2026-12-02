<script setup lang="ts">
import ModulePlaceholder from '../components/layout/ModulePlaceholder.vue'
import { findModule } from '../shared/constants/modules'

const module = findModule('idc')!
</script>

<template>
    <ModulePlaceholder :module="module" missing="idc.missing" />
</template>
