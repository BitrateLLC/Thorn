<script setup lang="ts">
import {
    TagsInputInput,
    TagsInputItem,
    TagsInputItemDelete,
    TagsInputItemText,
    TagsInputRoot,
} from 'reka-ui'

/** 邮箱域名列表：输入后按回车、空格或逗号添加，也可以一次粘贴多个 */
const domains = defineModel<string[]>({ required: true })
defineProps<{ id: string; disabled?: boolean }>()

/** 填成 @gmail.com 或整个邮箱时，只留下域名 */
const toDomain = (text: string) => text.trim().split('@').pop()!.toLowerCase()
</script>

<template>
    <TagsInputRoot
        :id="id"
        v-model="domains"
        class="flex min-h-9 w-full flex-wrap items-center gap-1.5 rounded-lg border border-base-300 bg-base-100 px-2 py-1.5 transition-colors focus-within:border-primary/60"
        :class="disabled && 'opacity-60'"
        :delimiter="/[\s,，;；、]+/"
        :convert-value="toDomain"
        :disabled="disabled"
        add-on-paste
        add-on-blur>
        <TagsInputItem
            v-for="domain in domains"
            :key="domain"
            :value="domain"
            class="flex items-center gap-1 rounded-md bg-base-200 py-0.5 pr-1 pl-2 text-[13px] data-[state=active]:bg-primary/15">
            <TagsInputItemText class="num" />
            <TagsInputItemDelete
                class="flex h-4 w-4 items-center justify-center rounded text-base-content/50 transition-colors hover:text-error"
                :aria-label="`移除 ${domain}`">
                <svg
                    viewBox="0 0 24 24"
                    class="h-3 w-3"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="2.2"
                    stroke-linecap="round"
                    aria-hidden="true">
                    <path d="M6 6l12 12M18 6 6 18" />
                </svg>
            </TagsInputItemDelete>
        </TagsInputItem>
        <TagsInputInput
            class="num h-6 min-w-32 flex-1 bg-transparent px-1 text-[13px] outline-none"
            autocapitalize="off"
            spellcheck="false"
            :placeholder="domains.length ? '' : '留空不限制，例如 gmail.com'" />
    </TagsInputRoot>
</template>
