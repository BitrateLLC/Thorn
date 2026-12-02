<script setup lang="ts">
import ModulePlaceholder from '../components/layout/ModulePlaceholder.vue'
import { findModule } from '../shared/constants/modules'

const module = findModule('gateway')!
</script>

<template>
    <ModulePlaceholder :module="module" missing="gateway.missing" />
</template>
