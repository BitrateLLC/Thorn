<script setup lang="ts">
import { RouterView } from 'vue-router'
import ConfirmDialog from './ConfirmDialog.vue'
import ToastContainer from './ToastContainer.vue'
import { useTheme } from './useTheme'
import { useToast } from './useToast'
import { initI18n } from '@thorn/i18n'

useTheme()
initI18n()
const { toasts } = useToast()
</script>

<template>
    <RouterView />
    <ConfirmDialog />
    <ToastContainer :toasts="toasts" />
</template>
