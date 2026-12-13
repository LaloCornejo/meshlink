import { useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { AlertTriangle, PanelLeft, PanelRight, X } from "lucide-react";

import { ActivityDialog } from "./components/ActivityDialog";
import { CanvasPane } from "./components/Canvas";
import { Inspector } from "./components/Inspector";
import { BrandMark } from "./components/BrandMark";
import { PairingDialog } from "./components/PairingDialog";
import { ScreenStage } from "./components/ScreenStage";
import { Sidebar } from "./components/Sidebar";
import { StatusBar } from "./components/StatusBar";
import { TitleBar } from "./components/TitleBar";
import { api } from "./lib/api";
import { buildPlates, computeBridges, computeEdge } from "./lib/layout";
import { useLayout } from "./lib/useLayout";
import { useStatus } from "./lib/useStatus";
import type { EdgeSide } from "./types";

export function App() {
  const { status, error, refresh } = useStatus();
  const {
    layout,
    loaded,
    move,
    arrange,
    setEdgeOverride,
    setResolvedSide,
  } = useLayout(status);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [pairingOpen, setPairingOpen] = useState(false);
  const [activityOpen, setActivityOpen] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);
  const [screenOpen, setScreenOpen] = useState(false);
  const [screenFrame, setScreenFrame] = useState<string | null>(null);
  const [leftCollapsed, setLeftCollapsed] = useState(
    () => localStorage.getItem("meshlink.sidebar.left") === "1",
  );
  const [rightCollapsed, setRightCollapsed] = useState(
    () => localStorage.getItem("meshlink.sidebar.right") === "1",
  );

  const toggleLeft = () => {
    const next = !leftCollapsed;
    setLeftCollapsed(next);
    localStorage.setItem("meshlink.sidebar.left", next ? "1" : "0");
  };

  const toggleRight = () => {
    const next = !rightCollapsed;
    setRightCollapsed(next);
    localStorage.setItem("meshlink.sidebar.right", next ? "1" : "0");
  };

  const plates = useMemo(
    () => (status && layout ? buildPlates(status, layout) : []),
    [status, layout],
  );
  const bridges = useMemo(() => computeBridges(plates), [plates]);
  const placement = useMemo(
    () => computeEdge(plates, status?.monitors ?? []),
    [plates, status?.monitors],
  );
  const effectiveSide: EdgeSide =
    layout && layout.edgeOverride !== "auto" ? layout.edgeOverride : placement.side;
  const selected = plates.find((plate) => plate.id === selectedId) ?? null;

  useEffect(() => {
    if (!selectedId && plates.length > 0) {
      const primary = plates.find((plate) => plate.primary) ?? plates[0];
      setSelectedId(primary.id);
    } else if (selectedId && !plates.some((plate) => plate.id === selectedId)) {
      setSelectedId(null);
    }
  }, [plates, selectedId]);

  useEffect(() => {
    if (!layout || status?.edgeRunning) return;
    if (layout.resolvedSide !== effectiveSide) {
      setResolvedSide(effectiveSide);
    }
  }, [effectiveSide, layout, setResolvedSide, status?.edgeRunning]);

  useEffect(() => {
    if (error) setNotice(error);
  }, [error]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "enter" || event.payload.type === "over") {
          setDragging(true);
          return;
        }
        if (event.payload.type === "leave") {
          setDragging(false);
          return;
        }
        if (event.payload.type === "drop") {
          setDragging(false);
          const path = event.payload.paths[0];
          if (!path) return;
          api
            .sendFile(path)
            .then(() => refresh())
            .catch((reason) => setNotice(String(reason)));
        }
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => unlisten?.();
  }, [refresh]);

  useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => setNotice(null), 9000);
    return () => clearTimeout(timer);
  }, [notice]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen<string>("video-frame", (event) => {
      setScreenFrame(event.payload);
    })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => unlisten?.();
  }, []);

  const act = async (run: () => Promise<unknown>) => {
    try {
      await run();
      await refresh();
    } catch (reason) {
      setNotice(String(reason));
    }
  };

  const setLaunchAtLogin = (enabled: boolean) => {
    void api
      .setLaunchAtLogin(enabled)
      .then(() => refresh())
      .catch((error: unknown) => setNotice(String(error)));
  };

  const openScreen = () => {
    setScreenOpen(true);
    void act(api.startScreen);
  };

  const closeScreen = () => {
    setScreenOpen(false);
    setScreenFrame(null);
    void act(api.stopScreen);
  };

  const boot = !status || !layout || !loaded;

  if (boot) {
    return (
      <div className="boot-screen">
        <div className="boot-mark">
          <BrandMark size={44} />
        </div>
        <h1 className="wordmark boot-wordmark">meshlink</h1>
        {error ? (
          <>
            <p className="boot-copy">The desktop shell did not answer.</p>
            <code className="boot-error">{error}</code>
            <button
              className="secondary-button boot-retry"
              onClick={() => void refresh()}
              type="button"
            >
              Retry
            </button>
          </>
        ) : (
          <p className="boot-copy">Starting meshlink.</p>
        )}
      </div>
    );
  }

  return (
    <div className="app-shell">
      {dragging && (
        <div className="drop-overlay">
          <div className="drop-card">
            <p className="micro">meshlink</p>
            <p className="drop-title">Drop a file to send to the Mac</p>
            <p className="drop-note">Edge control must be running.</p>
          </div>
        </div>
      )}

      <TitleBar status={status} onPair={() => setPairingOpen(true)} />

      <div
        className={`app-body${leftCollapsed ? " app-body--left-collapsed" : ""}${
          rightCollapsed ? " app-body--right-collapsed" : ""
        }`}
      >
        {!leftCollapsed && (
          <>
        <Sidebar
          between={placement.between}
          effectiveSide={effectiveSide}
          onPair={() => setPairingOpen(true)}
          onSelect={setSelectedId}
          onSetLaunchAtLogin={setLaunchAtLogin}
          onStartEdge={(side) =>
            void act(() => api.startEdge(side, placement.boundaryX))
          }
          onStartTarget={() => void act(api.startTarget)}
          onStopEdge={() => void act(api.stopEdge)}
          onStopTarget={() => void act(api.stopTarget)}
          onCollapse={toggleLeft}
          plates={plates}
          selectedId={selectedId}
          status={status}
        />
        <div className="body-divider" />
          </>
        )}
        <div className="canvas-area">
          {screenOpen ? (
            <ScreenStage frame={screenFrame} onClose={closeScreen} />
          ) : (
            <CanvasPane
              onArrange={arrange}
              onMove={move}
              onPair={() => setPairingOpen(true)}
              onSelect={setSelectedId}
              plates={plates}
              selectedId={selectedId}
              status={status}
            />
          )}
          {leftCollapsed && (
            <button
              className="pane-reopen pane-reopen--left"
              onClick={toggleLeft}
              title="Show left sidebar"
              type="button"
            >
              <PanelLeft aria-hidden="true" size={12} strokeWidth={1.6} />
              <span>Sidebar</span>
            </button>
          )}
          {rightCollapsed && (
            <button
              className="pane-reopen pane-reopen--right"
              onClick={toggleRight}
              title="Show right sidebar"
              type="button"
            >
              <PanelRight aria-hidden="true" size={12} strokeWidth={1.6} />
              <span>Inspector</span>
            </button>
          )}
        </div>
        {!rightCollapsed && (
          <>
        <div className="body-divider body-divider--inspector" />
        <Inspector
          onOpenScreen={openScreen}
          bridges={bridges}
          effectiveSide={effectiveSide}
          layout={layout}
          onSetEdgeOverride={setEdgeOverride}
          onStartEdge={(side) =>
            void act(() => api.startEdge(side, placement.boundaryX))
          }
          onStopEdge={() => void act(api.stopEdge)}
          onSendClipboard={() => void act(api.sendClipboard)}
          onFetchClipboard={() => void act(api.fetchClipboard)}
          onSendFile={(path) => void act(() => api.sendFile(path))}
          onUnpair={(deviceId) => {
            setSelectedId(null);
            void act(() => api.unpair(deviceId));
          }}
          onCollapse={toggleRight}
          placement={placement}
          plates={plates}
          selected={selected}
          status={status}
        />
          </>
        )}
      </div>

      <StatusBar onActivity={() => setActivityOpen(true)} status={status} />


      {notice && (
        <div className="notice" role="alert">
          <AlertTriangle aria-hidden="true" size={13} strokeWidth={1.6} />
          <span>{notice}</span>
          <button
            aria-label="Dismiss"
            className="icon-button notice__close"
            onClick={() => setNotice(null)}
            type="button"
          >
            <X aria-hidden="true" size={12} strokeWidth={1.6} />
          </button>
        </div>
      )}

      <PairingDialog
        onClose={() => setPairingOpen(false)}
        onNotice={setNotice}
        onRefresh={() => void refresh()}
        open={pairingOpen}
        status={status}
      />
      <ActivityDialog
        onClose={() => setActivityOpen(false)}
        onNotice={setNotice}
        open={activityOpen}
      />
    </div>
  );
}
