<script setup lang="ts">
import { RouterView } from 'vue-router'
import ConfirmDialog from './components/layout/ConfirmDialog.vue'
import ToastContainer from './components/layout/ToastContainer.vue'
import { useTheme } from './composables/useTheme'
import { useToast } from './composables/useToast'
import { initI18n } from './i18n'

useTheme()
initI18n()
const { toasts } = useToast()
</script>

<template>
    <RouterView />
    <ConfirmDialog />
    <ToastContainer :toasts="toasts" />
</template>
