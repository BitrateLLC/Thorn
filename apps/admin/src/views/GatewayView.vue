<script setup lang="ts">
import ModulePlaceholder from '../layout/ModulePlaceholder.vue'
import { findModule } from '../constants/modules'

const module = findModule('gateway')!
</script>

<template>
    <ModulePlaceholder :module="module" missing="gateway.missing" />
</template>
