export interface UserMetricsDelta {
    user: string
    up: number
    down: number
    active_conns: number
    online_ips: string[]
}

export interface MachineView {
    id: number
    machine_id: string
    name: string
    token: string
    remark: string
    /** 地区码（HK / JP / SG ...），用于卡片右上角旗帜 */
    region: string | null
    /** 流量上限（字节），用于算使用百分比；null 表示不限 */
    traffic_limit_bytes: number | null
    /** 到期时间（unix 秒），用于算剩余天数 */
    expires_at: number | null
    online: boolean
    sync_status: 'synced' | 'pending' | 'offline' | string
    desired_revision: number
    applied_revision: number
    routing: Record<string, unknown> | null
    agent_version: string | null
    os: string | null
    arch: string | null
    os_name: string | null
    kernel_version: string | null
    cpu_model: string | null
    cpu_cores: number | null
    virtualization: string | null
    tcp_cc: string | null
    ipv4: string | null
    ipv6: string | null
    supported_protocols: string[]
    supported_transports: string[]
    uptime_secs: number | null
    host_uptime_secs: number | null
    cpu_percent: number | null
    /** `cpu_percent` 兼容别名 */
    cpu_pct?: number | null
    load_1m: number | null
    load_5m: number | null
    load_15m: number | null
    processes: number | null
    mem_total_kb: number | null
    mem_avail_kb: number | null
    mem_total_bytes: number | null
    mem_used_bytes: number | null
    swap_total_bytes: number | null
    swap_used_bytes: number | null
    disk_total_bytes: number | null
    disk_used_bytes: number | null
    disk_total_kb?: number | null
    disk_used_kb?: number | null
    net_rx_bps: number | null
    net_tx_bps: number | null
    net_total_rx_bytes: number | null
    net_total_tx_bytes: number | null
    tcp_conns: number | null
    udp_conns: number | null
    remote_addr: string | null
    last_seen_at: number | null
    node_count: number
    enabled_node_count: number
    running_node_count: number
    active_conns: number
    total_up: number
    total_down: number
    created_at: number
    updated_at: number
}

export interface NodeView {
    id: number
    machine_id: string
    name: string
    tag: string
    protocol: string
    listen: string
    port: number
    enabled: boolean
    config: Record<string, unknown>
    users: Record<string, unknown>[]
    runtime_status: 'running' | 'error' | 'pending' | 'stopped' | 'disabled' | 'offline' | string
    runtime_error: string | null
    active_conns: number
    total_conns: number
    total_up: number
    total_down: number
    online_users: UserMetricsDelta[]
    last_report_at: number | null
    created_at: number
    updated_at: number
}

export interface SyncLogView {
    id: number
    machine_id: string
    event_type: string
    revision: number | null
    detail: string
    created_at: number
}

export interface OverviewResponse {
    machines_total: number
    machines_online: number
    nodes_total: number
    nodes_enabled: number
    nodes_running: number
    nodes_error: number
    active_conns: number
    total_up: number
    total_down: number
    sqlite_version: string
    migrations_applied: number
}

export interface DispatchResult {
    machine_id: string
    revision: number
    pushed: boolean
    node_count: number
}

export interface NodeMutationResponse {
    node: NodeView
    dispatch: DispatchResult
}

export interface CreateMachineReq {
    machine_id: string
    name: string
    token?: string
    remark: string
    region?: string | null
    traffic_limit_bytes?: number | null
    expires_at?: number | null
}

export interface UpdateMachineReq {
    name: string
    remark: string
    token?: string
    region?: string | null
    traffic_limit_bytes?: number | null
    expires_at?: number | null
}

export interface CreateNodeReq {
    machine_id: string
    name: string
    tag?: string
    protocol: string
    listen: string
    port: number
    enabled: boolean
    config: Record<string, unknown>
    users: Record<string, unknown>[]
}

export interface UpdateNodeReq {
    name: string
    tag: string
    protocol: string
    listen: string
    port: number
    enabled: boolean
    config: Record<string, unknown>
    users: Record<string, unknown>[]
}
