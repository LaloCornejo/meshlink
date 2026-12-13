import {
  Laptop,
  Monitor,
  PanelLeft,
  Plus,
  Smartphone,
  Tablet,
} from "lucide-react";

import { groupId, shortId } from "../lib/format";
import type { EdgeSide, PeerView, Platform, Plate, Status } from "../types";

interface SidebarProps {
  status: Status;
  plates: Plate[];
  effectiveSide: EdgeSide;
  between: boolean;
  selectedId: string | null;
  onSelect: (id: string) => void;
  onPair: () => void;
  onStartTarget: () => void;
  onStopTarget: () => void;
  onStartEdge: (side: EdgeSide) => void;
  onStopEdge: () => void;
  onCollapse: () => void;
  onSetLaunchAtLogin: (enabled: boolean) => void;
}

function PlatformIcon({ platform }: { platform: Platform }) {
  const size = 13;
  switch (platform) {
    case "mac":
      return <Laptop aria-hidden="true" size={size} strokeWidth={1.5} />;
    case "iphone":
      return <Smartphone aria-hidden="true" size={size} strokeWidth={1.5} />;
    case "ipad":
      return <Tablet aria-hidden="true" size={size} strokeWidth={1.5} />;
    default:
      return <Monitor aria-hidden="true" size={size} strokeWidth={1.5} />;
  }
}

function PeerRow({ peer }: { peer: PeerView }) {
  return (
    <div className="device-row device-row--static">
      <span className="device-row__icon">
        <PlatformIcon platform={peer.platform} />
      </span>
      <span className="device-row__name">{peer.name}</span>
      <span className="device-row__meta">
        {peer.online ? "online" : "paired"}
      </span>
    </div>
  );
}

export function Sidebar({
  status,
  plates,
  effectiveSide,
  between,
  selectedId,
  onSelect,
  onPair,
  onStartTarget,
  onStopTarget,
  onStartEdge,
  onStopEdge,
  onSetLaunchAtLogin,
  onCollapse,
}: SidebarProps) {
  const monitors = plates.filter((plate) => plate.kind === "monitor");
  const mac = plates.find((plate) => plate.kind === "mac");
  const pairedPeers = status.peers.filter(
    (peer) => peer.deviceId !== status.mac?.deviceId,
  );

  const state = !status.enginePresent
    ? "Engine missing"
    : status.targetRunning
      ? "Target live"
      : "Target stopped";
  const dot = !status.enginePresent
    ? "state-dot--error"
    : status.targetRunning
      ? "state-dot--live"
      : "state-dot--idle";

  return (
    <aside className="sidebar">
      <section className="sidebar__local">
        <div className="pane-heading">
          <p className="micro">This PC</p>
          <button
            aria-label="Hide left sidebar"
            className="pane-collapse"
            onClick={onCollapse}
            title="Hide left sidebar"
            type="button"
          >
            <PanelLeft aria-hidden="true" size={12} strokeWidth={1.6} />
          </button>
        </div>
        <h1 className="local-name">{status.name}</h1>
        <div className="status-line">
          <span className={`state-dot ${dot}`} />
          <span>{state}</span>
        </div>
        <button
          className="text-button sidebar__target-toggle"
          disabled={!status.enginePresent}
          onClick={status.targetRunning ? onStopTarget : onStartTarget}
          type="button"
        >
          {status.targetRunning ? "Stop target" : "Start target"}
        </button>
        <p className="fingerprint" title={groupId(status.deviceId)}>
          {status.deviceId ? shortId(status.deviceId) : "identity appears after the target starts"}
        </p>
      </section>

      <div className="hairline sidebar__hairline" />

      <section>
        <p className="micro sidebar__micro">Screens</p>
        <div className="device-list">
          {monitors.map((plate) => (
            <button
              aria-pressed={selectedId === plate.id}
              className={`device-row${selectedId === plate.id ? " device-row--selected" : ""}`}
              key={plate.id}
              onClick={() => onSelect(plate.id)}
              type="button"
            >
              <span className="device-row__icon">
                <PlatformIcon platform={plate.platform} />
              </span>
              <span className="device-row__name">{plate.name}</span>
              <span className="device-row__meta">{plate.detail}</span>
            </button>
          ))}
          {monitors.length === 0 && (
            <p className="sidebar__quiet">No displays reported.</p>
          )}

          {mac && (
            <button
              aria-pressed={selectedId === mac.id}
              className={`device-row${selectedId === mac.id ? " device-row--selected" : ""}`}
              onClick={() => onSelect(mac.id)}
              type="button"
            >
              <span className="device-row__icon">
                <PlatformIcon platform="mac" />
              </span>
              <span className="device-row__name">{mac.name}</span>
              <span className="device-row__meta">
                {mac.online ? "online" : "paired"}
              </span>
            </button>
          )}
        </div>
      </section>

      <section className="sidebar__paired">
        <p className="micro sidebar__micro">Paired</p>
        <div className="device-list">
          {status.mac && !mac && (
            <div className="device-row device-row--static">
              <span className="device-row__icon">
                <PlatformIcon platform="mac" />
              </span>
              <span className="device-row__name">{status.mac.name}</span>
              <span className="device-row__meta">
                {status.mac.online ? "online" : "paired"}
              </span>
            </div>
          )}
          {pairedPeers.map((peer) => (
            <PeerRow key={peer.deviceId} peer={peer} />
          ))}
          {!status.mac && pairedPeers.length === 0 && (
            <p className="sidebar__quiet">No paired devices.</p>
          )}
        </div>
        <button className="text-button sidebar__pair" onClick={onPair} type="button">
          <Plus aria-hidden="true" size={11} strokeWidth={2} />
          Pair a device
        </button>
      </section>

      {status.mac?.kind === "target" && (
        <section className="sidebar__edge">
          <p className="micro sidebar__micro">Edge control</p>
          {status.edgeRunning ? (
            <button className="text-button" onClick={onStopEdge} type="button">
              Stop edge control
            </button>
          ) : (
            <button
              className="text-button"
              disabled={!status.enginePresent}
              onClick={() => onStartEdge(effectiveSide)}
              type="button"
            >
              Start on the {between ? "inner" : effectiveSide} edge
            </button>
          )}
        </section>
      )}

      <section className="sidebar__startup">
        <p className="micro sidebar__micro">Startup</p>
        <label className="startup-toggle">
          <input
            checked={status.launchAtLogin}
            onChange={(event) => onSetLaunchAtLogin(event.target.checked)}
            type="checkbox"
          />
          <span>Launch at login</span>
        </label>
      </section>

      <div className="sidebar__spacer" />

      <div className="sidebar__engine">
        <p className="micro">Engine</p>
        <p className={`sidebar__engine-state${status.enginePresent ? "" : " sidebar__engine-state--bad"}`}>
          {status.enginePresent ? "meshlinkd ready" : "meshlinkd missing"}
        </p>
        <p className="sidebar__engine-detail">Windows shell · v{status.version}</p>
      </div>
    </aside>
  );
}
