import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import type { Status } from "../types";
import { api } from "./api";

export function useStatus() {
  const [status, setStatus] = useState<Status | null>(null);
  const [error, setError] = useState<string | null>(null);
  const inFlight = useRef(false);

  const refresh = useCallback(async () => {
    if (inFlight.current) return;
    inFlight.current = true;
    try {
      const next = await api.status();
      setStatus(next);
      setError(null);
    } catch (reason) {
      setError(String(reason));
    } finally {
      inFlight.current = false;
    }
  }, []);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;

    const tick = async () => {
      if (!active) return;
      await refresh();
      if (active) {
        timer = setTimeout(tick, 1300);
      }
    };

    const onFocus = () => {
      if (active) void refresh();
    };
    window.addEventListener("focus", onFocus);

    void tick();
    void listen("state-changed", () => {
      if (active) void refresh();
    })
      .then((stop) => {
        unlisten = stop;
      })
      .catch(() => {});

    return () => {
      active = false;
      if (timer) clearTimeout(timer);
      window.removeEventListener("focus", onFocus);
      unlisten?.();
    };
  }, [refresh]);

  return { status, error, refresh };
}
