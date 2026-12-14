import { useEffect, useState } from "react";
import { PanelRight } from "lucide-react";

import { groupId, platformLabel, scaleLabel } from "../lib/format";
import { monitorPlateId } from "../lib/layout";
import type { Bridge, Plate, Status } from "../types";

interface InspectorProps {
  status: Status;
  plates: Plate[];
  bridges: Bridge[];
  selected: Plate | null;
  onSendFile: (path: string) => void;
  onOpenScreen: () => void;
  onUnpair: (deviceId: string) => void;
  onCollapse: () => void;
}

function facingEdge(plate: Plate, neighbor: Plate, bridge: Bridge): string {
  if (bridge.vertical) {
    return plate.x < neighbor.x ? "Right" : "Left";
  }
  return plate.y < neighbor.y ? "Bottom" : "Top";
}

function InfoRow({
  label,
  value,
  mono = false,
}: {
  label: string;
  value: string;
  mono?: boolean;
}) {
  return (
    <div className="info-row">
      <span>{label}</span>
      <span className={mono ? "mono" : ""}>{value}</span>
    </div>
  );
}

function PaneHeading({ onCollapse }: { onCollapse: () => void }) {
  return (
    <div className="pane-heading">
      <p className="micro">Screen</p>
      <button
        aria-label="Hide right sidebar"
        className="pane-collapse"
        onClick={onCollapse}
        title="Hide right sidebar"
        type="button"
      >
        <PanelRight aria-hidden="true" size={12} strokeWidth={1.6} />
      </button>
    </div>
  );
}

export function Inspector({
  status,
  plates,
  bridges,
  selected,
  onSendFile,
  onOpenScreen,
  onUnpair,
  onCollapse,
}: InspectorProps) {
  const [confirmForget, setConfirmForget] = useState(false);
  const [filePath, setFilePath] = useState("");

  useEffect(() => {
    setConfirmForget(false);
  }, [selected?.id]);

  if (!selected) {
    return (
      <aside className="inspector">
        <PaneHeading onCollapse={onCollapse} />
        <p className="inspector-empty">Select a screen.</p>
      </aside>
    );
  }

  const monitor =
    selected.kind === "monitor"
      ? status.monitors.find((item) => monitorPlateId(item) === selected.id)
      : undefined;
  const selectedBridges = bridges.filter(
    (bridge) => bridge.aId === selected.id || bridge.bId === selected.id,
  );
  const isMac = selected.kind === "mac";
  const macTarget = isMac && status.mac?.kind === "target";

  return (
    <aside className="inspector">
      <PaneHeading onCollapse={onCollapse} />
      <h2 className="inspector-title">{selected.name}</h2>
      <p className="inspector-meta">
        <span>{platformLabel(selected.platform).toUpperCase()}</span>
        <span className="inspector-meta__dot">·</span>
        <span className="mono">{selected.detail}</span>
      </p>

      <div className="hairline inspector__hairline" />

      {monitor && (
        <>
          <p className="micro">Panel</p>
          <div className="info-table">
            <InfoRow label="Resolution" mono value={selected.detail} />
            <InfoRow
              label="Position"
              mono
              value={`${monitor.x}, ${monitor.y}`}
            />
            <InfoRow label="Scale" mono value={scaleLabel(monitor.scale)} />
            <InfoRow label="Role" value={monitor.primary ? "Primary" : "Extended"} />
          </div>
        </>
      )}

      {isMac && (
        <>
          <p className="micro">Role</p>
          <div className="info-table">
            <InfoRow
              label="Mode"
              value={
                status.mac?.kind === "target"
                  ? "This PC controls the Mac"
                  : "The Mac controls this PC"
              }
            />
            {status.mac?.address && (
              <InfoRow label="Target" mono value={status.mac.address} />
            )}
            <InfoRow
              label="State"
              value={selected.online ? "online" : "paired"}
            />
          </div>
        </>
      )}

      <div className="hairline inspector__hairline" />

      <p className="micro">Bridge</p>
      {selectedBridges.length > 0 ? (
        <div className="info-table">
          {selectedBridges.map((bridge) => {
            const neighborId =
              bridge.aId === selected.id ? bridge.bId : bridge.aId;
            const neighbor = plates.find((plate) => plate.id === neighborId);
            if (!neighbor) return null;
            return (
              <InfoRow
                key={bridge.id}
                label={`${facingEdge(selected, neighbor, bridge)} edge`}
                value={neighbor.name}
              />
            );
          })}
        </div>
      ) : (
        <p className="inspector-note">
          {isMac
            ? "No bridge. Dock the Mac against a PC screen edge."
            : "No bridge. Drag this screen against the Mac."}
        </p>
      )}

      {macTarget && (
        <>
          <div className="hairline inspector__hairline" />
          <p className="micro">Edge control</p>
          <div className="edge-state">
            <span
              className={`state-dot ${status.edgeRunning ? "state-dot--live" : "state-dot--idle"}`}
            />
            <span>
              {status.edgeRunning
                ? `Edge live on the ${status.edgeSide} edge`
                : "Waiting for the Mac…"}
            </span>
          </div>
          <div className="hairline inspector__hairline" />
          <p className="micro">Files</p>
          <input
            className="file-input"
            onChange={(event) => setFilePath(event.target.value)}
            placeholder="C:\path\to\file.zip"
            spellCheck={false}
            type="text"
            value={filePath}
          />
          <button
            className="secondary-button"
            disabled={!status.edgeRunning || !filePath.trim()}
            onClick={() => {
              onSendFile(filePath.trim());
              setFilePath("");
            }}
            type="button"
          >
            Send file
          </button>
          <p className="inspector-note">
            The Mac writes received files to Downloads/meshlink.
          </p>

          <div className="hairline inspector__hairline" />
          <p className="micro">Screen</p>
          <button
            className="secondary-button"
            disabled={!status.edgeRunning}
            onClick={onOpenScreen}
            type="button"
          >
            Show screen
          </button>
          <p className="inspector-note">
            Start edge control and take the pointer to see the Mac screen.
          </p>
        </>
      )}

      {isMac && !macTarget && (
        <>
          <div className="hairline inspector__hairline" />
          <p className="micro">Edge control</p>
          <p className="inspector-note">
            This Mac controls this PC, so edge capture runs on the Mac. To drive
            the Mac instead, pair this PC with the Mac's own pairing code.
          </p>
        </>
      )}

      <div className="inspector__spacer" />

      {isMac && status.mac && (
        <>
          <div className="hairline inspector__hairline" />
          <p className="micro">Identity</p>
          <p className="inspector-id mono" title={groupId(status.mac.deviceId)}>
            {groupId(status.mac.deviceId.slice(0, 16))}
          </p>
          <button
            className={`text-button inspector__forget${confirmForget ? " is-confirm" : ""}`}
            onClick={() => {
              if (!confirmForget) {
                setConfirmForget(true);
                return;
              }
              onUnpair(status.mac!.deviceId);
            }}
            type="button"
          >
            {confirmForget ? "Confirm removal" : "Forget this Mac"}
          </button>
        </>
      )}
    </aside>
  );
}
