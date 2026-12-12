import { useEffect, useMemo, useRef, useState } from "react";
import type {
  KeyboardEvent as ReactKeyboardEvent,
  PointerEvent as ReactPointerEvent,
} from "react";
import { ArrowLeftRight, Plus } from "lucide-react";

import { computeBridges, snapPlate, worldBox } from "../lib/layout";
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
  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const panDrag = useRef<{
    startX: number;
    startY: number;
    baseX: number;
    baseY: number;
    pointerId: number;
  } | null>(null);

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
  const fitScale =
    size.width <= 56 || size.height <= 56
      ? 0
      : Math.min(
          1,
          (size.width - 56) / boxWidth,
          (size.height - 56) / boxHeight,
        );
  const scale = fitScale * zoom;
  const baseOffsetX =
    (size.width - boxWidth * fitScale) / 2 - box.minX * fitScale;
  const baseOffsetY =
    (size.height - boxHeight * fitScale) / 2 - box.minY * fitScale;
  const offsetX = baseOffsetX + pan.x;
  const offsetY = baseOffsetY + pan.y;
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
    setGuide(snapped?.guide ?? null);
    onMove(plate.id, snapped?.x ?? proposed.x, snapped?.y ?? proposed.y);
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
    onMove(plate.id, plate.x + dx, plate.y + dy);
    setGuide(null);
  };

  const startPan = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    panDrag.current = {
      startX: event.clientX,
      startY: event.clientY,
      baseX: pan.x,
      baseY: pan.y,
      pointerId: event.pointerId,
    };
  };

  const movePan = (event: ReactPointerEvent<HTMLDivElement>) => {
    const drag = panDrag.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    setPan({
      x: drag.baseX + (event.clientX - drag.startX),
      y: drag.baseY + (event.clientY - drag.startY),
    });
  };

  const endPan = () => {
    panDrag.current = null;
  };

  const zoomAt = (event: React.WheelEvent<HTMLDivElement>) => {
    event.preventDefault();
    if (!fieldRef.current || scale <= 0) return;
    const rect = fieldRef.current.getBoundingClientRect();
    const screenX = event.clientX - rect.left;
    const screenY = event.clientY - rect.top;
    const boardX = (screenX - offsetX) / scale;
    const boardY = (screenY - offsetY) / scale;
    const next = Math.min(3, Math.max(0.35, zoom * (event.deltaY < 0 ? 1.1 : 0.9)));
    const nextScale = fitScale * next;
    setZoom(next);
    setPan({
      x: screenX - baseOffsetX - boardX * nextScale,
      y: screenY - baseOffsetY - boardY * nextScale,
    });
  };

  const resetView = () => {
    setZoom(1);
    setPan({ x: 0, y: 0 });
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
        <button
          className="capsule-button"
          onClick={() => {
            resetView();
            onArrange();
          }}
          type="button"
        >
          <ArrowLeftRight aria-hidden="true" size={11} strokeWidth={1.6} />
          <span>Arrange</span>
        </button>
      </div>

      <div
        className="canvas-field"
        onWheel={zoomAt}
        ref={fieldRef}
      >
        <Starfield />

        <div
          className="canvas-pan-surface"
          onPointerDown={startPan}
          onPointerMove={movePan}
          onPointerUp={endPan}
        />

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
