<script setup lang="ts">
import { computed } from 'vue'

/** 后台填写的纯文本：保留换行，网址变成可点的链接 */
const props = defineProps<{ text: string }>()

const parts = computed(() =>
    props.text.split(/(https?:\/\/[^\s<>"'，。；、！？（）【】《》「」]+)/).flatMap((text, i) => {
        if (i % 2 === 0) return [{ text, href: '' }]
        // 句末的英文标点不算网址的一部分
        const url = text.replace(/[.,;:!?)\]]+$/, '')
        return [
            { text: url, href: url },
            { text: text.slice(url.length), href: '' },
        ]
    }),
)
</script>

<template>
    <span class="break-words whitespace-pre-line"
        ><template v-for="(p, i) in parts" :key="i"
            ><a
                v-if="p.href"
                :href="p.href"
                target="_blank"
                rel="noopener noreferrer"
                class="text-primary underline-offset-2 hover:underline"
                >{{ p.text }}</a
            ><template v-else>{{ p.text }}</template></template
        ></span
    >
</template>
