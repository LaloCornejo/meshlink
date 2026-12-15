import { useEffect, useRef, useState } from "react";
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
import type { PairKind, Status } from "../types";

interface PairingDialogProps {
  open: boolean;
  status: Status;
  onClose: () => void;
  onRefresh: () => void;
  onNotice: (message: string) => void;
}

function roundedRect(
  context: CanvasRenderingContext2D,
  x: number,
  y: number,
  width: number,
  height: number,
  radius: number,
) {
  const r = Math.min(radius, width / 2, height / 2);
  context.beginPath();
  context.moveTo(x + r, y);
  context.lineTo(x + width - r, y);
  context.quadraticCurveTo(x + width, y, x + width, y + r);
  context.lineTo(x + width, y + height - r);
  context.quadraticCurveTo(x + width, y + height, x + width - r, y + height);
  context.lineTo(x + r, y + height);
  context.quadraticCurveTo(x, y + height, x, y + height - r);
  context.lineTo(x, y + r);
  context.quadraticCurveTo(x, y, x + r, y);
  context.closePath();
}

function drawStyledQR(canvas: HTMLCanvasElement, link: string, brand?: HTMLImageElement) {
  const size = 472;
  const ratio = Math.min(window.devicePixelRatio || 1, 2);
  canvas.width = size;
  canvas.height = size;
  const context = canvas.getContext("2d");
  if (!context) return;
  context.setTransform(ratio, 0, 0, ratio, 0, 0);
  const side = size / ratio;
  const scale = side / 236;

  const qr = QRCode.create(link, { errorCorrectionLevel: "H" });
  const count = qr.modules.size;
  const modules = qr.modules.data;

  const face = context.createLinearGradient(0, 0, side, side);
  face.addColorStop(0, "rgb(246, 253, 251)");
  face.addColorStop(1, "rgb(236, 242, 255)");
  const ink = context.createLinearGradient(0, 0, side, side);
  ink.addColorStop(0, "rgb(5, 51, 51)");
  ink.addColorStop(0.52, "rgb(10, 33, 66)");
  ink.addColorStop(1, "rgb(38, 18, 87)");

  roundedRect(context, 0, 0, side, side, 24 * scale);
  context.fillStyle = face;
  context.fill();

  const quiet = 4;
  const cell = side / (count + quiet * 2);
  const origin = quiet * cell;

  const isFinder = (row: number, column: number) =>
    (row < 7 && column < 7) ||
    (row < 7 && column >= count - 7) ||
    (row >= count - 7 && column < 7);

  const inset = cell * 0.04;
  const moduleSize = cell - inset * 2;
  for (let row = 0; row < count; row += 1) {
    for (let column = 0; column < count; column += 1) {
      if (!modules[row * count + column] || isFinder(row, column)) continue;
      roundedRect(
        context,
        origin + column * cell + inset,
        origin + row * cell + inset,
        moduleSize,
        moduleSize,
        moduleSize * 0.28,
      );
      context.fillStyle = ink;
      context.fill();
    }
  }

  const finders = [
    [0, 0],
    [0, count - 7],
    [count - 7, 0],
  ];
  for (const [row, column] of finders) {
    const x = origin + column * cell;
    const y = origin + row * cell;
    roundedRect(context, x, y, 7 * cell, 7 * cell, 1.75 * cell);
    context.fillStyle = ink;
    context.fill();
    roundedRect(context, x + cell, y + cell, 5 * cell, 5 * cell, 1.15 * cell);
    context.fillStyle = face;
    context.fill();
    roundedRect(context, x + 2 * cell, y + 2 * cell, 3 * cell, 3 * cell, 0.85 * cell);
    context.fillStyle = ink;
    context.fill();
  }

  const center = origin + (count * cell) / 2;
  const badgeRadius = cell * 4.6;
  context.beginPath();
  context.arc(center, center, badgeRadius, 0, Math.PI * 2);
  context.fillStyle = ink;
  context.fill();
  const ring = context.createLinearGradient(
    center - badgeRadius,
    center - badgeRadius,
    center + badgeRadius,
    center + badgeRadius,
  );
  ring.addColorStop(0, "rgb(95, 227, 206)");
  ring.addColorStop(1, "rgb(180, 155, 255)");
  context.beginPath();
  context.arc(center, center, badgeRadius - 1.5, 0, Math.PI * 2);
  context.strokeStyle = ring;
  context.lineWidth = 1.5;
  context.stroke();

  if (brand && brand.complete && brand.naturalWidth > 0) {
    context.save();
    context.beginPath();
    context.arc(center, center, badgeRadius - 1.5, 0, Math.PI * 2);
    context.clip();
    const iconSide = badgeRadius * 2 * 0.94;
    context.drawImage(
      brand,
      center - iconSide / 2,
      center - iconSide / 2,
      iconSide,
      iconSide,
    );
    context.restore();
  }
}

function QrTile({ link }: { link: string | null }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const brand = useRef<HTMLImageElement | null>(null);

  useEffect(() => {
    const image = new Image();
    image.onload = () => {
      brand.current = image;
      if (canvas.current && link) drawStyledQR(canvas.current, link, image);
    };
    image.src = "/brand.png";
    return () => {
      image.onload = null;
    };
  }, [link]);

  useEffect(() => {
    if (!canvas.current || !link) return;
    drawStyledQR(canvas.current, link, brand.current ?? undefined);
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
      <canvas aria-label="Pairing QR code" ref={canvas} />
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
  const pairing = status.pairing;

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
              <small>Show a code</small>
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
              {isTarget && <QrTile link={pairing.link} />}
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
              {isTarget && <QrTile link={pairing.link} />}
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
