import { invoke } from "@tauri-apps/api/core";

import type {
  ActivityView,
  EdgeSide,
  LayoutSettings,
  Status,
} from "../types";

export const api = {
  status: () => invoke<Status>("status"),
  startTarget: () => invoke<void>("start_target"),
  stopTarget: () => invoke<void>("stop_target"),
  startPairing: (host: string | null) =>
    invoke<void>("start_pairing", { host: host || null }),
  pairWithLink: (link: string) => invoke<void>("pair_with_link", { link }),
  confirmPairing: () => invoke<void>("confirm_pairing"),
  cancelPairing: () => invoke<void>("cancel_pairing"),
  startEdge: (side: EdgeSide, atX?: number | null) =>
    invoke<void>("start_edge", { side, atX: atX ?? null }),
  stopEdge: () => invoke<void>("stop_edge"),
  sendClipboard: () => invoke<void>("send_clipboard"),
  fetchClipboard: () => invoke<void>("fetch_clipboard"),
  sendFile: (path: string) => invoke<void>("send_file", { path }),
  startScreen: () => invoke<void>("start_screen"),
  stopScreen: () => invoke<void>("stop_screen"),
  saveLayout: (settings: LayoutSettings) =>
    invoke<void>("save_layout", { settings }),
  loadLayout: () => invoke<LayoutSettings>("load_layout"),
  activity: (since: number) => invoke<ActivityView>("activity", { since }),
  unpair: (deviceId: string) => invoke<void>("unpair", { deviceId }),
  openDataDir: () => invoke<void>("open_data_dir"),
  setLaunchAtLogin: (enabled: boolean) =>
    invoke<boolean>("set_launch_at_login", { enabled }),
};
