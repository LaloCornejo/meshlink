import { useEffect, useMemo, useRef, useState } from "react";
import type {
  KeyboardEvent as ReactKeyboardEvent,
  PointerEvent as ReactPointerEvent,
} from "react";
import { ArrowLeftRight, Plus } from "lucide-react";

import {
  clampPlate,
  computeBridges,
  snapPlate,
  worldBox,
} from "../lib/layout";
import type { Guide, Plate, Status } from "../types";
import { PlateView } from "./Plate";
import { Starfield } from "./Starfield";

interface CanvasProps {
  status: Status;
  plates: Plate[];
  selectedId: string | null;
  onSelect: (id: string) => void;
  onMove: (id: string, x: number, y: number) => void;
  onArrange: () => void;
  onPair: () => void;
}

interface DragState {
  id: string;
  pointerId: number;
  startClientX: number;
  startClientY: number;
  baseX: number;
  baseY: number;
}

export function CanvasPane({
  status,
  plates,
  selectedId,
  onSelect,
  onMove,
  onArrange,
  onPair,
}: CanvasProps) {
  const fieldRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef<DragState | null>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });
  const [draggingId, setDraggingId] = useState<string | null>(null);
  const [guide, setGuide] = useState<Guide | null>(null);

  useEffect(() => {
    const element = fieldRef.current;
    if (!element) return;
    const observer = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (!entry) return;
      const width = Math.round(entry.contentRect.width);
      const height = Math.round(entry.contentRect.height);
      setSize((current) =>
        current.width === width && current.height === height
          ? current
          : { width, height },
      );
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const box = useMemo(() => worldBox(status), [status]);
  const boxWidth = Math.max(1, box.maxX - box.minX);
  const boxHeight = Math.max(1, box.maxY - box.minY);
  const scale =
    size.width <= 56 || size.height <= 56
      ? 0
      : Math.min(
          1,
          (size.width - 56) / boxWidth,
          (size.height - 56) / boxHeight,
        );
  const offsetX = (size.width - boxWidth * scale) / 2 - box.minX * scale;
  const offsetY = (size.height - boxHeight * scale) / 2 - box.minY * scale;
  const bridges = useMemo(() => computeBridges(plates), [plates]);
  const hasMac = plates.some((plate) => plate.kind === "mac");

  const toScreen = (x: number, y: number) => ({
    x: offsetX + x * scale,
    y: offsetY + y * scale,
  });

  const startDrag = (
    event: ReactPointerEvent<HTMLDivElement>,
    plate: Plate,
  ) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.currentTarget.focus();
    event.currentTarget.setPointerCapture(event.pointerId);
    dragRef.current = {
      id: plate.id,
      pointerId: event.pointerId,
      startClientX: event.clientX,
      startClientY: event.clientY,
      baseX: plate.x,
      baseY: plate.y,
    };
    onSelect(plate.id);
    setDraggingId(plate.id);
    setGuide(null);
  };

  const moveDrag = (
    event: ReactPointerEvent<HTMLDivElement>,
    plate: Plate,
  ) => {
    const drag = dragRef.current;
    if (!drag || drag.id !== plate.id || scale <= 0) return;
    const dx = (event.clientX - drag.startClientX) / scale;
    const dy = (event.clientY - drag.startClientY) / scale;
    const proposed: Plate = {
      ...plate,
      x: drag.baseX + dx,
      y: drag.baseY + dy,
    };
    const snapped = snapPlate(
      proposed,
      plates.filter((other) => other.id !== plate.id),
      14 / scale,
      28 / scale,
    );
    const x = snapped?.x ?? proposed.x;
    const y = snapped?.y ?? proposed.y;
    const clamped = clampPlate(x, y, plate, box);
    setGuide(snapped?.guide ?? null);
    onMove(plate.id, clamped.x, clamped.y);
  };

  const endDrag = () => {
    dragRef.current = null;
    setDraggingId(null);
    setGuide(null);
  };

  const nudge = (
    event: ReactKeyboardEvent<HTMLDivElement>,
    plate: Plate,
  ) => {
    const step = event.shiftKey ? 40 : 10;
    let dx = 0;
    let dy = 0;
    switch (event.key) {
      case "ArrowLeft":
        dx = -step;
        break;
      case "ArrowRight":
        dx = step;
        break;
      case "ArrowUp":
        dy = -step;
        break;
      case "ArrowDown":
        dy = step;
        break;
      default:
        return;
    }
    event.preventDefault();
    onSelect(plate.id);
    const clamped = clampPlate(plate.x + dx, plate.y + dy, plate, box);
    onMove(plate.id, clamped.x, clamped.y);
    setGuide(null);
  };

  return (
    <section className="canvas-pane">
      <div className="canvas-header">
        <div>
          <h2 className="canvas-title">Arrangement</h2>
          <p className="canvas-subtitle">
            Drag a screen against another to bridge their edges.
          </p>
        </div>
        <button className="capsule-button" onClick={onArrange} type="button">
          <ArrowLeftRight aria-hidden="true" size={11} strokeWidth={1.6} />
          <span>Arrange</span>
        </button>
      </div>

      <div className="canvas-field" ref={fieldRef}>
        <Starfield />

        <svg aria-hidden="true" className="bridge-layer">
          {bridges.map((bridge) => {
            const start = toScreen(bridge.startX, bridge.startY);
            const end = toScreen(bridge.endX, bridge.endY);
            const middle = toScreen(bridge.midX, bridge.midY);
            return (
              <g key={bridge.id}>
                <line
                  stroke="var(--ion)"
                  strokeOpacity="0.12"
                  strokeWidth="9"
                  x1={start.x}
                  x2={end.x}
                  y1={start.y}
                  y2={end.y}
                />
                <line
                  stroke="var(--ion)"
                  strokeOpacity="0.9"
                  strokeWidth="1.4"
                  x1={start.x}
                  x2={end.x}
                  y1={start.y}
                  y2={end.y}
                />
                <circle
                  cx={middle.x}
                  cy={middle.y}
                  fill="var(--ion)"
                  fillOpacity="0.12"
                  r="7"
                />
                <circle cx={middle.x} cy={middle.y} fill="var(--ion)" r="2.4" />
              </g>
            );
          })}
        </svg>

        {plates.map((plate, index) => {
          const position = toScreen(plate.x, plate.y);
          return (
            <PlateView
              dragging={draggingId === plate.id}
              index={index}
              key={plate.id}
              onKeyDown={(event) => nudge(event, plate)}
              onPointerDown={(event) => startDrag(event, plate)}
              onPointerMove={(event) => moveDrag(event, plate)}
              onPointerUp={endDrag}
              plate={plate}
              selected={selectedId === plate.id}
              style={{
                left: position.x,
                top: position.y,
                width: Math.max(12, plate.width * scale),
                height: Math.max(12, plate.height * scale),
              }}
            />
          );
        })}

        {bridges.map((bridge) => {
          const middle = toScreen(bridge.midX, bridge.midY);
          return (
            <span
              className="bridge-label"
              key={`${bridge.id}-label`}
              style={{
                left: middle.x + (bridge.vertical ? 28 : 0),
                top: middle.y + (bridge.vertical ? 0 : 26),
              }}
            >
              Link
            </span>
          );
        })}

        {guide && (
          <span
            className="dock-guide"
            style={{
              left: offsetX + guide.x * scale,
              top: offsetY + guide.y * scale,
              width: Math.max(2, guide.width * scale),
              height: Math.max(2, guide.height * scale),
            }}
          />
        )}

        {plates.length === 0 && (
          <div className="canvas-empty">
            <p>Windows reported no displays.</p>
          </div>
        )}

        {plates.length > 0 && !hasMac && (
          <div className="canvas-empty">
            <p>Pair a Mac to add its screen.</p>
            <button className="capsule-button" onClick={onPair} type="button">
              <Plus aria-hidden="true" size={11} strokeWidth={2} />
              <span>Pair a device</span>
            </button>
          </div>
        )}
      </div>
    </section>
  );
}
