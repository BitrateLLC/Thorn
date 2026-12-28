<script setup lang="ts">
/** 支付方式的图标，按收款方式画：人工、银行卡、人民币、比特币、多种加密货币；其他用钱包。 */
defineProps<{ kind: string }>()

const paths: Record<string, string[]> = {
    manual: ['M9 5H6.5v15.5h11V5H15', 'M9 3.5h6v3H9Z', 'm9 13.5 2.2 2.2 4-4.4'],
    stripe: ['M3 6.5h18v11H3Z', 'M3 10.3h18M6.5 14.3h3.5'],
    epay: ['m6.5 4 5.5 7.5L17.5 4M12 11.5V20M7.5 12h9M7.5 15.8h9'],
    btcpay: ['M8 5v14M8 5h5.6a3.4 3.4 0 0 1 0 6.8H8M13.6 11.8h.7a3.6 3.6 0 0 1 0 7.2H8M10 3v2M13 3v2M10 19v2M13 19v2'],
    nowpayments: ['M9 3.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11Z', 'M17 9.9a5.5 5.5 0 1 1-7.4 7.4'],
}
const fallback = ['M4 7.5h14.5a1.5 1.5 0 0 1 1.5 1.5v9.5H5.5A1.5 1.5 0 0 1 4 17Z', 'M4 7.5 15.5 4v3.5M16 13.7h.01']
</script>

<template>
    <svg
        viewBox="0 0 24 24"
        class="h-5 w-5 shrink-0"
        fill="none"
        stroke="currentColor"
        stroke-width="1.7"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true">
        <path v-for="d in paths[kind] ?? fallback" :key="d" :d="d" />
    </svg>
</template>
