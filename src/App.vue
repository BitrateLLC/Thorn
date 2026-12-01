<script setup lang="ts">
import { RouterView } from 'vue-router'
import ToastContainer from './components/layout/ToastContainer.vue'
import { useTheme } from './composables/useTheme'
import { useToast } from './composables/useToast'

useTheme()
const { toasts } = useToast()
</script>

<template>
    <RouterView />
    <ToastContainer :toasts="toasts" />
</template>
