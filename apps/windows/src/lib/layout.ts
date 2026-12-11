import type {
  Box,
  Bridge,
  EdgePlacement,
  Guide,
  LayoutSettings,
  MonitorView,
  Platform,
  Plate,
  Point,
  Status,
} from "../types";

const SCALE = 0.16;
const MAC_SCREEN_WIDTH = 1512;
const MAC_SCREEN_HEIGHT = 982;
export const MAC_WIDTH = MAC_SCREEN_WIDTH * SCALE;
export const MAC_HEIGHT = MAC_SCREEN_HEIGHT * SCALE;
const GUTTER_X = 130;
const GUTTER_Y = 120;
const MIN_OVERLAP = 32;

function round(value: number): number {
  return Math.round(value * 100) / 100;
}

export function monitorPlateId(monitor: MonitorView): string {
  return `screen:${monitor.id}`;
}

export function macPlateId(deviceId: string): string {
  return `mac:${deviceId}`;
}

export function autoLayout(
  status: Status,
  macWidth = MAC_SCREEN_WIDTH,
): Record<string, Point> {
  const positions: Record<string, Point> = {};
  let minX = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;

  for (const monitor of status.monitors) {
    const x = monitor.x * SCALE;
    const y = monitor.y * SCALE;
    const width = monitor.width * SCALE;
    const height = monitor.height * SCALE;
    positions[monitorPlateId(monitor)] = {
      x: round(x),
      y: round(y),
    };
    minX = Math.min(minX, x);
    maxX = Math.max(maxX, x + width);
    maxY = Math.max(maxY, y + height);
  }

  if (status.mac) {
    positions[macPlateId(status.mac.deviceId)] = {
      x: round((minX + maxX) / 2 - (macWidth * SCALE) / 2),
      y: round(Number.isFinite(maxY) ? maxY : 0),
    };
  }

  return positions;
}

export function buildPlates(
  status: Status,
  layout: LayoutSettings,
): Plate[] {
  const automatic = autoLayout(status, layout.macWidth);
  const monitors = [...status.monitors].sort(
    (left, right) => left.x - right.x || left.y - right.y,
  );

  const plates: Plate[] = monitors.map((monitor) => {
    const id = monitorPlateId(monitor);
    const point = layout.positions[id] ?? automatic[id] ?? { x: 0, y: 0 };
    return {
      id,
      kind: "monitor",
      name: monitor.name,
      platform: "windows" as Platform,
      x: point.x,
      y: point.y,
      width: monitor.width * SCALE,
      height: monitor.height * SCALE,
      online: true,
      primary: monitor.primary,
      scale: monitor.scale,
      detail: `${monitor.width} × ${monitor.height}`,
    };
  });

  if (status.mac) {
    const id = macPlateId(status.mac.deviceId);
    const point = layout.positions[id] ?? automatic[id] ?? { x: 0, y: 0 };
    plates.push({
      id,
      kind: "mac",
      name: status.mac.name,
      platform: "mac",
      x: point.x,
      y: point.y,
      width: (layout.macWidth || MAC_SCREEN_WIDTH) * SCALE,
      height: (layout.macHeight || MAC_SCREEN_HEIGHT) * SCALE,
      online: status.mac.online,
      primary: false,
      address: status.mac.address,
      detail: "Paired",
    });
  }

  return plates;
}

export function reconcileLayout(
  previous: LayoutSettings,
  status: Status,
  reset = false,
): LayoutSettings {
  const automatic = autoLayout(status, previous.macWidth);
  const ids = new Set(Object.keys(automatic));
  const positions: Record<string, Point> = reset
    ? { ...automatic }
    : { ...previous.positions };
  let changed = reset;

  for (const id of ids) {
    if (!(id in positions)) {
      positions[id] = automatic[id]!;
      changed = true;
    }
  }
  for (const id of Object.keys(positions)) {
    if (!ids.has(id)) {
      delete positions[id];
      changed = true;
    }
  }

  if (!changed) {
    return previous;
  }
  return {
    ...previous,
    positions,
  };
}

export function computeEdge(
  plates: Plate[],
  monitors: MonitorView[],
): EdgePlacement {
  const mac = plates.find((plate) => plate.kind === "mac");
  const monitorPlates = plates
    .filter((plate) => plate.kind === "monitor")
    .sort((left, right) => left.x - right.x);
  if (!mac || monitorPlates.length === 0) {
    return { side: "right", between: false, boundaryX: null };
  }
  const minX = Math.min(...monitorPlates.map((plate) => plate.x));
  const maxX = Math.max(...monitorPlates.map((plate) => plate.x + plate.width));
  const minY = Math.min(...monitorPlates.map((plate) => plate.y));
  const maxY = Math.max(...monitorPlates.map((plate) => plate.y + plate.height));
  const center = mac.x + mac.width / 2;
  const centerY = mac.y + mac.height / 2;

  if (center <= minX) return { side: "left", between: false, boundaryX: null };
  if (center >= maxX) return { side: "right", between: false, boundaryX: null };
  if (centerY <= minY) return { side: "top", between: false, boundaryX: null };
  if (centerY >= maxY) return { side: "bottom", between: false, boundaryX: null };

  let boundaryX: number | null = null;
  for (let index = 0; index < monitorPlates.length - 1; index += 1) {
    const left = monitorPlates[index];
    const right = monitorPlates[index + 1];
    if (center >= left.x && center <= right.x + right.width) {
      const real = monitors.find((monitor) => `screen:${monitor.id}` === left.id);
      if (real) boundaryX = real.x + real.width;
      break;
    }
  }
  return {
    side: center < (minX + maxX) / 2 ? "left" : "right",
    between: true,
    boundaryX,
  };
}

export function worldBox(status: Status): Box {
  const automatic = autoLayout(status);
  const points: Array<{ x: number; y: number; width: number; height: number }> =
    [];

  for (const monitor of status.monitors) {
    const point = automatic[monitorPlateId(monitor)];
    if (!point) continue;
    points.push({
      x: point.x,
      y: point.y,
      width: monitor.width * SCALE,
      height: monitor.height * SCALE,
    });
  }
  if (status.mac) {
    const point = automatic[macPlateId(status.mac.deviceId)];
    if (point) {
      points.push({
        x: point.x,
        y: point.y,
        width: MAC_WIDTH,
        height: MAC_HEIGHT,
      });
    }
  }

  if (points.length === 0) {
    return { minX: -600, minY: -400, maxX: 600, maxY: 400 };
  }
  const minX = Math.min(...points.map((point) => point.x)) - GUTTER_X;
  const minY = Math.min(...points.map((point) => point.y)) - GUTTER_Y;
  const maxX =
    Math.max(...points.map((point) => point.x + point.width)) + GUTTER_X;
  const maxY =
    Math.max(...points.map((point) => point.y + point.height)) + GUTTER_Y;
  return { minX, minY, maxX, maxY };
}

export function clampPlate(
  x: number,
  y: number,
  plate: Plate,
  box: Box,
): Point {
  const margin = 10;
  return {
    x: Math.min(
      Math.max(x, box.minX + margin),
      Math.max(box.minX + margin, box.maxX - margin - plate.width),
    ),
    y: Math.min(
      Math.max(y, box.minY + margin),
      Math.max(box.minY + margin, box.maxY - margin - plate.height),
    ),
  };
}

export function snapPlate(
  plate: Plate,
  others: Plate[],
  tolerance: number,
  minOverlap: number,
): { x: number; y: number; guide: Guide } | null {
  let best: { distance: number; x: number; y: number; guide: Guide } | null =
    null;

  const consider = (distance: number, x: number, y: number, guide: Guide) => {
    if (best === null || distance < best.distance) {
      best = { distance, x, y, guide };
    }
  };

  for (const other of others) {
    if (other.id === plate.id) continue;
    const otherRight = other.x + other.width;
    const otherBottom = other.y + other.height;

    if (Math.abs(plate.x - otherRight) <= tolerance) {
      const overlap =
        Math.min(otherBottom, plate.y + plate.height) - Math.max(other.y, plate.y);
      if (overlap >= minOverlap) {
        consider(
          Math.abs(plate.x - otherRight),
          otherRight,
          plate.y,
          {
            x: otherRight - 1,
            y: Math.max(other.y, plate.y),
            width: 2,
            height: overlap,
          },
        );
      }
    }

    const leftX = other.x - plate.width;
    if (Math.abs(plate.x - leftX) <= tolerance) {
      const overlap =
        Math.min(otherBottom, plate.y + plate.height) - Math.max(other.y, plate.y);
      if (overlap >= minOverlap) {
        consider(Math.abs(plate.x - leftX), leftX, plate.y, {
          x: other.x - 1,
          y: Math.max(other.y, plate.y),
          width: 2,
          height: overlap,
        });
      }
    }

    if (Math.abs(plate.y - otherBottom) <= tolerance) {
      const overlap =
        Math.min(otherRight, plate.x + plate.width) - Math.max(other.x, plate.x);
      if (overlap >= minOverlap) {
        consider(
          Math.abs(plate.y - otherBottom),
          plate.x,
          otherBottom,
          {
            x: Math.max(other.x, plate.x),
            y: otherBottom - 1,
            width: overlap,
            height: 2,
          },
        );
      }
    }

    const topY = other.y - plate.height;
    if (Math.abs(plate.y - topY) <= tolerance) {
      const overlap =
        Math.min(otherRight, plate.x + plate.width) - Math.max(other.x, plate.x);
      if (overlap >= minOverlap) {
        consider(Math.abs(plate.y - topY), plate.x, topY, {
          x: Math.max(other.x, plate.x),
          y: other.y - 1,
          width: overlap,
          height: 2,
        });
      }
    }
  }

  return best;
}

export function computeBridges(plates: Plate[]): Bridge[] {
  const mac = plates.find((plate) => plate.kind === "mac");
  if (!mac) return [];
  const monitors = plates.filter((plate) => plate.kind === "monitor");
  const bridges: Bridge[] = [];

  for (const monitor of monitors) {
    const verticalOverlap =
      Math.min(mac.y + mac.height, monitor.y + monitor.height) -
      Math.max(mac.y, monitor.y);
    const horizontalOverlap =
      Math.min(mac.x + mac.width, monitor.x + monitor.width) -
      Math.max(mac.x, monitor.x);

    const candidates: Array<{ overlap: number; bridge: Bridge }> = [];

    if (
      verticalOverlap >= MIN_OVERLAP &&
      Math.abs(mac.x - (monitor.x + monitor.width)) <= 3
    ) {
      const start = Math.max(mac.y, monitor.y);
      const end = Math.min(mac.y + mac.height, monitor.y + monitor.height);
      candidates.push({
        overlap: verticalOverlap,
        bridge: {
          id: `${monitor.id}-${mac.id}-right`,
          aId: monitor.id,
          bId: mac.id,
          startX: mac.x,
          startY: start,
          endX: mac.x,
          endY: end,
          midX: mac.x,
          midY: (start + end) / 2,
          vertical: true,
        },
      });
    }
    if (
      verticalOverlap >= MIN_OVERLAP &&
      Math.abs(monitor.x - (mac.x + mac.width)) <= 3
    ) {
      const start = Math.max(mac.y, monitor.y);
      const end = Math.min(mac.y + mac.height, monitor.y + monitor.height);
      candidates.push({
        overlap: verticalOverlap,
        bridge: {
          id: `${monitor.id}-${mac.id}-left`,
          aId: monitor.id,
          bId: mac.id,
          startX: monitor.x,
          startY: start,
          endX: monitor.x,
          endY: end,
          midX: monitor.x,
          midY: (start + end) / 2,
          vertical: true,
        },
      });
    }
    if (
      horizontalOverlap >= MIN_OVERLAP &&
      Math.abs(mac.y - (monitor.y + monitor.height)) <= 3
    ) {
      const start = Math.max(mac.x, monitor.x);
      const end = Math.min(mac.x + mac.width, monitor.x + monitor.width);
      candidates.push({
        overlap: horizontalOverlap,
        bridge: {
          id: `${monitor.id}-${mac.id}-bottom`,
          aId: monitor.id,
          bId: mac.id,
          startX: start,
          startY: mac.y,
          endX: end,
          endY: mac.y,
          midX: (start + end) / 2,
          midY: mac.y,
          vertical: false,
        },
      });
    }
    if (
      horizontalOverlap >= MIN_OVERLAP &&
      Math.abs(monitor.y - (mac.y + mac.height)) <= 3
    ) {
      const start = Math.max(mac.x, monitor.x);
      const end = Math.min(mac.x + mac.width, monitor.x + monitor.width);
      candidates.push({
        overlap: horizontalOverlap,
        bridge: {
          id: `${monitor.id}-${mac.id}-top`,
          aId: monitor.id,
          bId: mac.id,
          startX: start,
          startY: monitor.y,
          endX: end,
          endY: monitor.y,
          midX: (start + end) / 2,
          midY: monitor.y,
          vertical: false,
        },
      });
    }

    candidates.sort((left, right) => right.overlap - left.overlap);
    if (candidates[0]) bridges.push(candidates[0].bridge);
  }

  return bridges;
}
