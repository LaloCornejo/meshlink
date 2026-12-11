import { useEffect, useRef, useState } from "react";
import { FolderOpen, X } from "lucide-react";

import { api } from "../lib/api";
import type { LogLine } from "../types";

interface ActivityDialogProps {
  open: boolean;
  onClose: () => void;
  onNotice: (message: string) => void;
}

export function ActivityDialog({
  open,
  onClose,
  onNotice,
}: ActivityDialogProps) {
  const [lines, setLines] = useState<LogLine[]>([]);
  const [autoScroll, setAutoScroll] = useState(true);
  const listRef = useRef<HTMLDivElement>(null);
  const cursor = useRef(0);

  useEffect(() => {
    if (!open) return;
    setLines([]);
    cursor.current = 0;
    setAutoScroll(true);
    let active = true;
    let timer: ReturnType<typeof setTimeout> | undefined;

    const poll = async () => {
      try {
        const view = await api.activity(cursor.current);
        if (!active) return;
        if (view.lines.length > 0) {
          setLines((current) => [...current, ...view.lines]);
        }
        cursor.current = view.next;
      } catch {
        // Keep the last good output.
      }
      if (active) {
        timer = setTimeout(poll, 900);
      }
    };
    void poll();

    return () => {
      active = false;
      if (timer) clearTimeout(timer);
    };
  }, [open]);

  useEffect(() => {
    if (!autoScroll) return;
    const element = listRef.current;
    if (element) element.scrollTop = element.scrollHeight;
  }, [lines, autoScroll]);

  useEffect(() => {
    if (!open) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  return (
    <div
      className="modal-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        aria-label="Activity"
        aria-modal="true"
        className="activity-panel"
        role="dialog"
      >
        <header className="dialog-header">
          <div>
            <h2 className="dialog-title">Activity</h2>
            <p className="dialog-subtitle">meshlinkd output, newest last.</p>
          </div>
          <button
            aria-label="Close"
            className="icon-button"
            onClick={onClose}
            type="button"
          >
            <X aria-hidden="true" size={14} strokeWidth={1.6} />
          </button>
        </header>

        <div
          className="activity-list"
          onScroll={(event) => {
            const element = event.currentTarget;
            const atBottom =
              element.scrollHeight - element.scrollTop - element.clientHeight <
              36;
            setAutoScroll(atBottom);
          }}
          ref={listRef}
        >
          {lines.length === 0 && (
            <p className="activity-empty">No engine output yet.</p>
          )}
          {lines.map((line) => (
            <div className="activity-line" key={line.seq}>
              <span className="activity-source">{line.source}</span>
              <span className="activity-text">{line.text}</span>
            </div>
          ))}
        </div>

        <footer className="activity-footer">
          <button
            className="text-button"
            onClick={() => {
              void api.openDataDir().catch((reason) => onNotice(String(reason)));
            }}
            type="button"
          >
            <FolderOpen aria-hidden="true" size={11} strokeWidth={1.6} />
            Open data folder
          </button>
          <button className="secondary-button" onClick={onClose} type="button">
            Close
          </button>
        </footer>
      </div>
    </div>
  );
}
