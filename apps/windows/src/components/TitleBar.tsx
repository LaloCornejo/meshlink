import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Maximize2,
  Minus,
  PanelLeft,
  PanelRight,
  Plus,
  X,
} from "lucide-react";

import { groupId, shortId } from "../lib/format";
import type { Status } from "../types";
import { BrandMark } from "./BrandMark";

interface TitleBarProps {
  status: Status;
  onPair: () => void;
  leftCollapsed: boolean;
  rightCollapsed: boolean;
  onToggleLeft: () => void;
  onToggleRight: () => void;
}

export function TitleBar({
  status,
  onPair,
  leftCollapsed,
  rightCollapsed,
  onToggleLeft,
  onToggleRight,
}: TitleBarProps) {
  const appWindow = getCurrentWindow();

  const minimize = () => {
    void appWindow.minimize().catch(() => {});
  };
  const toggleMaximize = () => {
    void appWindow.toggleMaximize().catch(() => {});
  };
  const close = () => {
    void appWindow.close().catch(() => {});
  };

  const state = status.enginePresent
    ? status.targetRunning
      ? "Target live"
      : "Target stopped"
    : "Engine missing";
  const dot = !status.enginePresent
    ? "state-dot--error"
    : status.targetRunning
      ? "state-dot--live"
      : "state-dot--idle";

  return (
    <header
      className="titlebar"
      onDoubleClick={(event) => {
        if ((event.target as HTMLElement).closest("button, .local-pill")) return;
        toggleMaximize();
      }}
    >
      <div className="titlebar__identity" data-tauri-drag-region>
        <BrandMark size={26} />
        <span className="wordmark">meshlink</span>
      </div>

      <div className="titlebar__drag" data-tauri-drag-region />

      <div className="titlebar__actions">
        <button
          aria-label={leftCollapsed ? "Show left sidebar" : "Hide left sidebar"}
          aria-pressed={!leftCollapsed}
          className={`sidebar-toggle${leftCollapsed ? "" : " sidebar-toggle--on"}`}
          onClick={onToggleLeft}
          title={leftCollapsed ? "Show left sidebar" : "Hide left sidebar"}
          type="button"
        >
          <PanelLeft aria-hidden="true" size={13} strokeWidth={1.6} />
        </button>
        <button
          aria-label={rightCollapsed ? "Show right sidebar" : "Hide right sidebar"}
          aria-pressed={!rightCollapsed}
          className={`sidebar-toggle${rightCollapsed ? "" : " sidebar-toggle--on"}`}
          onClick={onToggleRight}
          title={rightCollapsed ? "Show right sidebar" : "Hide right sidebar"}
          type="button"
        >
          <PanelRight aria-hidden="true" size={13} strokeWidth={1.6} />
        </button>

        <div className="local-pill" title={groupId(status.deviceId)}>
          <span className={`state-dot ${dot}`} />
          <span>{status.name}</span>
          <span className="local-pill__id">
            {status.deviceId ? shortId(status.deviceId) : "identity pending"}
          </span>
        </div>

        <button className="capsule-button" onClick={onPair} type="button">
          <Plus aria-hidden="true" size={11} strokeWidth={2} />
          <span>Pair</span>
        </button>

        <div className="window-controls">
          <button
            aria-label="Minimize"
            className="window-control"
            onClick={minimize}
            title="Minimize"
            type="button"
          >
            <Minus aria-hidden="true" size={13} strokeWidth={1.6} />
          </button>
          <button
            aria-label="Maximize"
            className="window-control"
            onClick={toggleMaximize}
            title="Maximize"
            type="button"
          >
            <Maximize2 aria-hidden="true" size={11} strokeWidth={1.6} />
          </button>
          <button
            aria-label="Close to tray"
            className="window-control window-control--close"
            onClick={close}
            title="Close to tray"
            type="button"
          >
            <X aria-hidden="true" size={13} strokeWidth={1.6} />
          </button>
        </div>
      </div>

      <span className="visually-hidden">{state}</span>
    </header>
  );
}
