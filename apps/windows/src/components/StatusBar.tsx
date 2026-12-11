import { Activity } from "lucide-react";

import type { Status } from "../types";

interface StatusBarProps {
  status: Status;
  onActivity: () => void;
}

export function StatusBar({ status, onActivity }: StatusBarProps) {
  const dot = !status.enginePresent
    ? "state-dot--error"
    : status.targetRunning
      ? "state-dot--live"
      : "state-dot--idle";
  const targetText = !status.enginePresent
    ? "meshlinkd missing"
    : status.targetRunning
      ? "Target live"
      : "Target stopped";

  return (
    <footer className="statusbar">
      <span className="statusbar__group">
        <span className={`state-dot ${dot}`} />
        <span>{targetText}</span>
        <span className="statusbar__sep">·</span>
        <span>{status.monitors.length} screens</span>
        {status.edgeRunning && (
          <>
            <span className="statusbar__sep">·</span>
            <span>Edge live on the {status.edgeSide}</span>
          </>
        )}
      </span>

      <span className="statusbar__log" title={status.lastLine ?? undefined}>
        {status.lastLine ?? ""}
      </span>

      <span className="statusbar__group">
        <button className="text-button statusbar__activity" onClick={onActivity} type="button">
          <Activity aria-hidden="true" size={11} strokeWidth={1.6} />
          Activity
        </button>
        <span className="statusbar__sep">·</span>
        <span className="mono">v{status.version}</span>
      </span>
    </footer>
  );
}
