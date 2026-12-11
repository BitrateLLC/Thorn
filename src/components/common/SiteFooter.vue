<script setup lang="ts">
const year = Math.max(2027, new Date().getFullYear())
</script>

<template>
    <footer class="front-container py-8 text-center text-[13px] text-base-content/55">
        © {{ year }} Bitrate LLC. All rights reserved.
    </footer>
</template>
