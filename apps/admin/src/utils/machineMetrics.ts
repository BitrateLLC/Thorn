import type { MachineView } from '@thorn/api/models'
import { formatBytes } from '@thorn/shared/utils/format'

/** 一项资源用量：pct 为 null 表示 Agent 还没上报 */
export interface Usage {
    pct: number | null
    detail: string
}

const EMPTY: Usage = { pct: null, detail: '暂无数据' }

function usage(used: number | null, total: number | null): Usage {
    if (!total || used === null) return EMPTY
    return {
        pct: Math.min(100, (used / total) * 100),
        detail: `${formatBytes(used)} / ${formatBytes(total)}`,
    }
}

/** 优先用字节字段，旧版 Agent 只上报 KB */
function pickBytes(bytes: number | null | undefined, kb: number | null | undefined): number | null {
    if (bytes !== null && bytes !== undefined) return bytes
    return kb !== null && kb !== undefined ? kb * 1024 : null
}

export function cpuUsage(m: MachineView): Usage {
    const raw = m.cpu_percent ?? m.cpu_pct ?? null
    const loads = [m.load_1m, m.load_5m, m.load_15m]
    const detail = loads.every((v) => v === null)
        ? m.cpu_cores
            ? `${m.cpu_cores} 核`
            : EMPTY.detail
        : `负载 ${loads.map((v) => (v === null ? '-' : v.toFixed(2))).join(' / ')}`
    return { pct: raw === null ? null : Math.max(0, Math.min(100, raw)), detail }
}

export function memUsage(m: MachineView): Usage {
    const usedKb =
        m.mem_total_kb !== null && m.mem_avail_kb !== null ? Math.max(0, m.mem_total_kb - m.mem_avail_kb) : null
    return usage(pickBytes(m.mem_used_bytes, usedKb), pickBytes(m.mem_total_bytes || null, m.mem_total_kb))
}

export function diskUsage(m: MachineView): Usage {
    return usage(pickBytes(m.disk_used_bytes, m.disk_used_kb), pickBytes(m.disk_total_bytes || null, m.disk_total_kb))
}

export function swapUsage(m: MachineView): Usage {
    if (m.swap_total_bytes === 0) return { pct: null, detail: '未启用' }
    return usage(m.swap_used_bytes, m.swap_total_bytes)
}
