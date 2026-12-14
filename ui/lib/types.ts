// The shape of what the Rust sampler hands the UI, mirroring `rtm-types`'
// `Snapshot` and friends. Values arrive as JSON, so this file is the only
// place the boundary is described.

export interface ProcRow {
  pid: number;
  parent: number | null;
  name: string;
  exe: string;
  cmd: string;
  user: string;
  status: string;
  cpu: number;
  mem: number;
  virt: number;
  disk_read: number;
  disk_write: number;
  /** Bytes per second, from the ETW session (0 without elevation). */
  net_rx: number;
  net_tx: number;
  start_time: number;
  run_secs: number;
  threads: number;
  handles: number;
  gpu: number;
  has_window: boolean;
  topmost: boolean;
  efficiency: boolean;
}

export interface DiskInfo {
  name: string;
  mount: string;
  total: number;
  available: number;
}

export interface NetInfo {
  name: string;
  mac: string;
  rx_rate: number;
  tx_rate: number;
  total_rx: number;
  total_tx: number;
}

export interface Snapshot {
  procs: ProcRow[];
  cpu_total: number;
  cpu_brand: string;
  cpu_freq_mhz: number;
  ncpus: number;
  /** Utilisation of every logical processor. */
  cores: number[];
  physical_cores: number;
  mem_used: number;
  mem_total: number;
  mem_available: number;
  disks: DiskInfo[];
  nets: NetInfo[];
  uptime: number;
  host_name: string;
  thread_count: number;
  gpu_util: number;
  gpu_dedicated_used: number;
  gpu_shared_used: number;
  gpu_name: string;
  gpu_driver: string;
  gpu_memory: number;
  disk_active: number;
  disk_latency_ms: number;
  pool_paged: number;
  pool_nonpaged: number;
  cache_bytes: number;
  commit: number;
  commit_limit: number;
  handles_total: number;
}

export interface CpuTopology {
  physical_cores: number;
  performance_cores: number;
  efficiency_cores: number;
  logical: number;
  hybrid: boolean;
  l1_bytes: number;
  l1_caches: number;
  l2_bytes: number;
  l2_caches: number;
  l3_bytes: number;
  l3_caches: number;
}

export interface MemoryModule {
  locator: string;
  manufacturer: string;
  capacity: number;
  speed: number;
}

export interface Volume {
  mount: string;
  label: string;
  file_system: string;
  total: number;
  free: number;
}

export interface Adapter {
  name: string;
  mac: string;
  ips: string[];
  dhcp: boolean;
  gateway: string;
}

export interface Hardware {
  memory: MemoryModule[];
  memory_slots: number;
  memory_type: string;
  memory_speed: number;
  physical_disks: string[];
  volumes: Volume[];
  adapters: Adapter[];
}

export const EMPTY_HARDWARE: Hardware = {
  memory: [],
  memory_slots: 0,
  memory_type: "",
  memory_speed: 0,
  physical_disks: [],
  volumes: [],
  adapters: [],
};

export interface ServiceItem {
  name: string;
  display: string;
  description: string;
  group: string;
  status: string;
  start_type: string;
  pid: number;
  running: boolean;
}

export interface StartupItem {
  name: string;
  command: string;
  publisher: string;
  location: string;
  enabled: boolean;
  /** `Low` | `Medium` | `High` | `Very high`, empty when unreadable. */
  impact: string;
  hive_user: boolean;
  approved_key: string;
}

export interface SessionInfo {
  id: number;
  user: string;
  client: string;
  state: string;
}

export interface ConnInfo {
  protocol: string;
  local: string;
  remote: string;
  state: string;
  pid: number;
  process: string;
}

export interface AppEntry {
  name: string;
  cpu_seconds: number;
  network_bytes: number;
  metered_bytes: number;
  tile_updates: number;
}

/** What every action answers with. */
export interface ActionResult {
  ok: boolean;
  key?: string;
  args?: string[];
  count?: number;
  path?: string;
}

export const EMPTY_SNAPSHOT: Snapshot = {
  procs: [],
  cpu_total: 0,
  cpu_brand: "",
  cpu_freq_mhz: 0,
  ncpus: 1,
  cores: [],
  physical_cores: 0,
  mem_used: 0,
  mem_total: 0,
  mem_available: 0,
  disks: [],
  nets: [],
  uptime: 0,
  host_name: "",
  thread_count: 0,
  gpu_util: 0,
  gpu_dedicated_used: 0,
  gpu_shared_used: 0,
  gpu_name: "",
  gpu_driver: "",
  gpu_memory: 0,
  disk_active: 0,
  disk_latency_ms: 0,
  pool_paged: 0,
  pool_nonpaged: 0,
  cache_bytes: 0,
  commit: 0,
  commit_limit: 0,
  handles_total: 0,
};
