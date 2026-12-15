import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  Check,
  Copy,
  Link2,
  X,
} from "lucide-react";
import QRCode from "qrcode";

import { api } from "../lib/api";
import { formatSas } from "../lib/format";
import { visualFrames } from "../lib/visualCode";
import { PairingCloud } from "./PairingCloud";
import type { PairKind, Status } from "../types";

interface PairingDialogProps {
  open: boolean;
  status: Status;
  onClose: () => void;
  onRefresh: () => void;
  onNotice: (message: string) => void;
}

function QrTile({ link }: { link: string | null }) {
  const canvas = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    if (!canvas.current || !link) return;
    void QRCode.toCanvas(canvas.current, link, {
      width: 224,
      margin: 1,
      errorCorrectionLevel: "M",
      color: { dark: "#06080C", light: "#F4F8F9" },
    }).catch(() => {});
  }, [link]);

  if (!link) {
    return (
      <div className="qr-tile qr-tile--empty">
        <span className="micro">Building code</span>
      </div>
    );
  }

  return (
    <div className="qr-tile">
      <canvas ref={canvas} />
    </div>
  );
}

function SasBlock({ sas }: { sas: string }) {
  return (
    <div className="sas-block">
      <span className="sas">{formatSas(sas)}</span>
      <span className="sas-hint">Compare this code on both screens.</span>
    </div>
  );
}

function SuccessMark() {
  return (
    <span className="success-mark" aria-hidden="true">
      <Check size={24} strokeWidth={1.4} />
    </span>
  );
}

export function PairingDialog({
  open,
  status,
  onClose,
  onRefresh,
  onNotice,
}: PairingDialogProps) {
  const [tab, setTab] = useState<PairKind>("target");
  const [host, setHost] = useState("");
  const [link, setLink] = useState("");
  const [busy, setBusy] = useState(false);
  const [confirmed, setConfirmed] = useState(false);
  const [copied, setCopied] = useState(false);
  const [showQR, setShowQR] = useState(false);
  const pairing = status.pairing;
  const cloud = useMemo(
    () => (pairing.link ? visualFrames(pairing.link) : null),
    [pairing.link],
  );

  const close = async () => {
    try {
      await api.cancelPairing();
    } catch {
      // The dialog still closes; the next start cancels an old listener.
    }
    onRefresh();
    onClose();
  };

  useEffect(() => {
    if (!open) return;
    if (pairing.kind) setTab(pairing.kind);
    setBusy(false);
    setConfirmed(false);
    setCopied(false);
    setShowQR(false);
  }, [open, pairing.kind]);

  useEffect(() => {
    if (pairing.phase !== "confirming") setConfirmed(false);
  }, [pairing.phase]);

  useEffect(() => {
    if (!open) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        void close();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, pairing.phase]);

  const startTargetPairing = async () => {
    setBusy(true);
    try {
      await api.startPairing(host.trim() || null);
    } catch (reason) {
      onNotice(String(reason));
    } finally {
      setBusy(false);
      onRefresh();
    }
  };

  const startControllerPairing = async () => {
    if (!link.trim()) return;
    setBusy(true);
    try {
      await api.pairWithLink(link);
    } catch (reason) {
      onNotice(String(reason));
    } finally {
      setBusy(false);
      onRefresh();
    }
  };

  const confirm = async () => {
    setBusy(true);
    try {
      await api.confirmPairing();
      setConfirmed(true);
    } catch (reason) {
      onNotice(String(reason));
    } finally {
      setBusy(false);
      onRefresh();
    }
  };

  const retry = async () => {
    setBusy(true);
    try {
      await api.cancelPairing();
    } catch {
      // Idle state is enough.
    } finally {
      setBusy(false);
      onRefresh();
    }
  };

  const copyLink = async () => {
    if (!pairing.link) return;
    try {
      await navigator.clipboard.writeText(pairing.link);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      onNotice("Could not copy. Select the link and press Ctrl+C.");
    }
  };

  const pasteLink = async () => {
    try {
      const text = await navigator.clipboard.readText();
      setLink(text.trim());
    } catch {
      onNotice("Clipboard read was blocked. Click the field and press Ctrl+V.");
    }
  };

  if (!open) return null;

  const idle = pairing.phase === "idle";
  const isTarget = (pairing.kind ?? tab) === "target";
  const codeCarrier = isTarget ? (
    <>
      {cloud && !showQR ? (
        <PairingCloud
          frames={cloud}
          mode={pairing.phase === "confirming" ? "confirming" : "waiting"}
        />
      ) : (
        <QrTile link={pairing.link} />
      )}
      {cloud && (
        <button
          className="text-button pairing-cloud__toggle"
          onClick={() => setShowQR((value) => !value)}
          type="button"
        >
          {showQR ? "Use cloud" : "Use QR"}
        </button>
      )}
    </>
  ) : null;

  return (
    <div
      className="modal-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) void close();
      }}
    >
      <div
        aria-label="Pair a device"
        aria-modal="true"
        className="pairing-panel"
        role="dialog"
      >
        <header className="dialog-header">
          <div>
            <h2 className="dialog-title">Pair a device</h2>
            <p className="dialog-subtitle">
              {idle
                ? isTarget
                  ? "Show a code from this PC."
                  : "Use a code from the Mac."
                : isTarget
                  ? "Keep this window open until the device confirms."
                  : "Keep this window open until the Mac confirms."}
            </p>
          </div>
          <button
            aria-label="Close"
            className="icon-button"
            onClick={() => void close()}
            type="button"
          >
            <X aria-hidden="true" size={14} strokeWidth={1.6} />
          </button>
        </header>

        {idle && (
          <div className="pair-tabs" role="tablist">
            <button
              aria-selected={tab === "target"}
              className={`pair-tab${tab === "target" ? " is-on" : ""}`}
              onClick={() => setTab("target")}
              role="tab"
              type="button"
            >
              <span>This PC as target</span>
              <small>Show a cloud</small>
            </button>
            <button
              aria-selected={tab === "controller"}
              className={`pair-tab${tab === "controller" ? " is-on" : ""}`}
              onClick={() => setTab("controller")}
              role="tab"
              type="button"
            >
              <span>This PC as controller</span>
              <small>Use a Mac link</small>
            </button>
          </div>
        )}

        <div className="pairing-body">
          {idle && tab === "target" && (
            <div className="pair-form">
              <p className="pair-lede">
                Pair a Mac, iPhone, or iPad with this PC. The six-digit code
                appears after the other device scans or pastes the link.
              </p>
              <label className="field">
                <span className="micro">Address override</span>
                <input
                  className="text-input"
                  onChange={(event) => setHost(event.target.value)}
                  placeholder="Automatic (LAN address)"
                  spellCheck={false}
                  value={host}
                />
              </label>
              <p className="field-hint">
                Set this when the other device reaches the PC over Tailscale or
                a second network.
              </p>
              <button
                className="primary-button"
                disabled={busy || !status.enginePresent}
                onClick={() => void startTargetPairing()}
                type="button"
              >
                <Link2 aria-hidden="true" size={11} strokeWidth={1.8} />
                Show pairing code
              </button>
              <p className="pair-note">
                The target stays live. The pairing listener uses port 47802.
              </p>
            </div>
          )}

          {idle && tab === "controller" && (
            <div className="pair-form">
              <p className="pair-lede">
                Pair this PC with a Mac so the PC can drive the Mac's screen
                edge. Paste the Mac's pairing link below.
              </p>
              <label className="field">
                <span className="micro">Pairing link</span>
                <textarea
                  className="text-input text-area"
                  onChange={(event) => setLink(event.target.value)}
                  placeholder="meshlink://pair?v=1&h=…&p=47802&tp=47800&d=…"
                  rows={3}
                  spellCheck={false}
                  value={link}
                />
              </label>
              <div className="button-row">
                <button
                  className="secondary-button"
                  onClick={() => void pasteLink()}
                  type="button"
                >
                  Paste
                </button>
                <button
                  className="primary-button"
                  disabled={busy || !status.enginePresent || !link.trim()}
                  onClick={() => void startControllerPairing()}
                  type="button"
                >
                  Connect
                </button>
              </div>
              <p className="pair-note">
                Keep both machines on the same LAN or Tailscale network. The Mac
                must be showing a fresh pairing code.
              </p>
            </div>
          )}

          {pairing.phase === "waiting" && (
            <div className="pair-flow">
              {codeCarrier}
              {isTarget && pairing.link && (
                <div className="link-row">
                  <code className="link-code">{pairing.link}</code>
                  <button
                    aria-label="Copy pairing link"
                    className="icon-button"
                    onClick={() => void copyLink()}
                    title="Copy link"
                    type="button"
                  >
                    {copied ? (
                      <Check aria-hidden="true" size={12} strokeWidth={2} />
                    ) : (
                      <Copy aria-hidden="true" size={12} strokeWidth={1.6} />
                    )}
                  </button>
                </div>
              )}
              {!isTarget && (
                <div className="waiting-block">
                  <span className="spinner" />
                  <p>Connecting to the Mac.</p>
                </div>
              )}
              <div className="status-line status-line--center">
                <span className="state-dot state-dot--idle" />
                <span>
                  {isTarget ? "Waiting for a device." : "Waiting for the Mac."}
                </span>
              </div>
              <button
                className="secondary-button"
                onClick={() => void close()}
                type="button"
              >
                Cancel
              </button>
            </div>
          )}

          {pairing.phase === "confirming" && !pairing.sas && (
            <div className="pair-flow">
              <div className="waiting-block">
                <span className="spinner" />
                <p>Waiting for the code.</p>
              </div>
              <button
                className="secondary-button"
                onClick={() => void close()}
                type="button"
              >
                Cancel
              </button>
            </div>
          )}

          {pairing.phase === "confirming" && pairing.sas && (
            <div className="pair-flow">
              {codeCarrier}
              <SasBlock sas={pairing.sas} />
              <p className="pair-note pair-note--center">
                {isTarget
                  ? "Confirm only if this code matches the other device."
                  : "Confirm only if this code matches the Mac."}
              </p>
              <button
                className="primary-button"
                disabled={busy || confirmed}
                onClick={() => void confirm()}
                type="button"
              >
                {confirmed ? "Confirmed" : "Codes match"}
              </button>
              <button
                className="secondary-button"
                onClick={() => void close()}
                type="button"
              >
                Cancel
              </button>
            </div>
          )}

          {pairing.phase === "paired" && (
            <div className="pair-flow pair-flow--result">
              <SuccessMark />
              <h3 className="result-title">
                {pairing.message ?? "Device paired."}
              </h3>
              <p className="pair-note pair-note--center">
                {isTarget
                  ? "The device can now connect to this PC."
                  : "Arrange the Mac's screen on the canvas, then start edge control."}
              </p>
              <button
                className="primary-button"
                onClick={() => void close()}
                type="button"
              >
                Done
              </button>
            </div>
          )}

          {pairing.phase === "failed" && (
            <div className="pair-flow pair-flow--result">
              <span className="error-mark" aria-hidden="true">
                <AlertTriangle size={22} strokeWidth={1.4} />
              </span>
              <h3 className="result-title">Pairing stopped.</h3>
              <p className="pair-error">
                {pairing.message ?? "The other device did not complete pairing."}
              </p>
              <p className="pair-note pair-note--center">
                Check that both devices are on the same network and that the
                code has not expired.
              </p>
              <button
                className="secondary-button"
                disabled={busy}
                onClick={() => void retry()}
                type="button"
              >
                Try again
              </button>
            </div>
          )}

        </div>
      </div>
    </div>
  );
}
