import type {
  CSSProperties,
  KeyboardEvent as ReactKeyboardEvent,
  PointerEvent as ReactPointerEvent,
} from "react";

import { platformLabel } from "../lib/format";
import type { Plate } from "../types";

interface PlateViewProps {
  plate: Plate;
  selected: boolean;
  dragging: boolean;
  index: number;
  style: CSSProperties;
  onPointerDown: (event: ReactPointerEvent<HTMLDivElement>) => void;
  onPointerMove: (event: ReactPointerEvent<HTMLDivElement>) => void;
  onPointerUp: (event: ReactPointerEvent<HTMLDivElement>) => void;
  onKeyDown: (event: ReactKeyboardEvent<HTMLDivElement>) => void;
}

export function PlateView({
  plate,
  selected,
  dragging,
  index,
  style,
  onPointerDown,
  onPointerMove,
  onPointerUp,
  onKeyDown,
}: PlateViewProps) {
  const classes = [
    "plate",
    selected ? "plate--selected" : "",
    dragging ? "plate--dragging" : "",
    plate.online ? "" : "plate--offline",
    plate.kind === "mac" ? "plate--mac" : "",
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <div
      aria-label={`${plate.name}, ${platformLabel(plate.platform)}, ${plate.detail}`}
      className={classes}
      onKeyDown={onKeyDown}
      onPointerCancel={onPointerUp}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      role="button"
      style={{ ...style, animationDelay: `${index * 40}ms` }}
      tabIndex={0}
      title={`${plate.name} · ${plate.detail}`}
    >
      <span className="plate__lit-edge" />
      <span className="plate__content">
        <span className="plate__head">
          <span className="plate__name">{plate.name}</span>
          <span
            className={`state-dot ${plate.online ? "state-dot--live" : "state-dot--idle"}`}
          />
        </span>
        <span className="plate__foot">
          {plate.kind === "mac" && (
            <>
              <span className="plate__platform">Mac</span>
              <span className="plate__rule" />
            </>
          )}
          <span className="plate__detail">{plate.detail}</span>
        </span>
      </span>
    </div>
  );
}
