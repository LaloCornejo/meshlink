export type Platform = "windows" | "mac" | "iphone" | "ipad" | "device";

export type PairKind = "target" | "controller";
export type PairPhase = "idle" | "waiting" | "confirming" | "paired" | "failed";
export type EdgeSide = "left" | "right" | "top" | "bottom";
export type EdgeOverride = "auto" | EdgeSide;

export interface MonitorView {
  id: string;
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  scale: number;
  primary: boolean;
}

export interface PeerView {
  deviceId: string;
  name: string;
  pairedAt: number;
  online: boolean;
  platform: Platform;
}

export interface MacView {
  deviceId: string;
  name: string;
  kind: "target" | "controller";
  online: boolean;
  address: string | null;
}

export interface PairingView {
  kind: PairKind | null;
  phase: PairPhase;
  link: string | null;
  sas: string | null;
  message: string | null;
}

export interface Status {
  name: string;
  platform: string;
  version: string;
  deviceId: string;
  dataDir: string;
  enginePath: string;
  enginePresent: boolean;
  targetRunning: boolean;
  edgeRunning: boolean;
  edgeSide: EdgeSide;
  edgeOverride: EdgeOverride;
  monitors: MonitorView[];
  peers: PeerView[];
  mac: MacView | null;
  pairing: PairingView;
  lastLine: string | null;
  launchAtLogin: boolean;
}

export interface Point {
  x: number;
  y: number;
}

export interface LayoutSettings {
  positions: Record<string, Point>;
  edgeOverride: EdgeOverride;
  resolvedSide: EdgeSide;
  macWidth: number;
  macHeight: number;
  revision: number;
}

export interface LogLine {
  seq: number;
  source: string;
  text: string;
}

export interface ActivityView {
  lines: LogLine[];
  next: number;
}

export type PlateKind = "monitor" | "mac";

export interface Plate {
  id: string;
  kind: PlateKind;
  name: string;
  platform: Platform;
  x: number;
  y: number;
  width: number;
  height: number;
  online: boolean;
  primary: boolean;
  scale?: number;
  address?: string | null;
  detail: string;
}

export interface Bridge {
  id: string;
  aId: string;
  bId: string;
  startX: number;
  startY: number;
  endX: number;
  endY: number;
  midX: number;
  midY: number;
  vertical: boolean;
}

export interface Guide {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Box {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

export interface EdgePlacement {
  side: EdgeSide;
  between: boolean;
  boundaryX: number | null;
}
