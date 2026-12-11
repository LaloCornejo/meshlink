import { useCallback, useEffect, useRef, useState } from "react";

import type { LayoutSettings, Status } from "../types";
import { api } from "./api";
import { reconcileLayout } from "./layout";

export function useLayout(status: Status | null) {
  const [layout, setLayout] = useState<LayoutSettings | null>(null);
  const saved = useRef("");

  useEffect(() => {
    let active = true;
    api
      .loadLayout()
      .then((settings) => {
        if (!active) return;
        setLayout(settings);
        saved.current = JSON.stringify(settings);
      })
      .catch(() => {
        if (!active) return;
        const fallback: LayoutSettings = {
          positions: {},
          edgeOverride: "auto",
          resolvedSide: "right",
          macWidth: 1512,
          macHeight: 982,
          revision: 0,
        };
        setLayout(fallback);
        saved.current = JSON.stringify(fallback);
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    if (!status || !layout) return;
    const next = reconcileLayout(layout, status);
    if (next !== layout) {
      setLayout({ ...next, revision: Date.now() });
    }
  }, [status, layout]);

  useEffect(() => {
    if (!layout) return;
    const serialized = JSON.stringify(layout);
    if (serialized === saved.current) return;
    const timer = setTimeout(() => {
      void api
        .saveLayout(layout)
        .then(() => {
          saved.current = serialized;
        })
        .catch(() => {});
    }, 350);
    return () => clearTimeout(timer);
  }, [layout]);

  useEffect(() => {
    const timer = setInterval(() => {
      api
        .loadLayout()
        .then((remote) => {
          setLayout((current) => {
            if (!current) return remote;
            if (remote.revision > current.revision) {
              saved.current = JSON.stringify(remote);
              return remote;
            }
            return current;
          });
        })
        .catch(() => {});
    }, 2000);
    return () => clearInterval(timer);
  }, []);

  const arrange = useCallback(() => {
    if (!status) return;
    setLayout((previous) =>
      previous
        ? { ...reconcileLayout(previous, status, true), revision: Date.now() }
        : previous,
    );
  }, [status]);

  const move = useCallback((id: string, x: number, y: number) => {
    const nextX = Math.round(x * 100) / 100;
    const nextY = Math.round(y * 100) / 100;
    setLayout((previous) => {
      if (!previous) return previous;
      const current = previous.positions[id];
      if (current && current.x === nextX && current.y === nextY) {
        return previous;
      }
      return {
        ...previous,
        revision: Date.now(),
        positions: {
          ...previous.positions,
          [id]: { x: nextX, y: nextY },
        },
      };
    });
  }, []);

  const setEdgeOverride = useCallback(
    (value: LayoutSettings["edgeOverride"]) => {
      setLayout((previous) =>
        previous
          ? { ...previous, edgeOverride: value, revision: Date.now() }
          : previous,
      );
    },
    [],
  );

  const setResolvedSide = useCallback((side: LayoutSettings["resolvedSide"]) => {
    setLayout((previous) =>
      previous && previous.resolvedSide !== side
        ? { ...previous, resolvedSide: side }
        : previous,
    );
  }, []);

  return {
    layout,
    loaded: layout !== null,
    move,
    arrange,
    setEdgeOverride,
    setResolvedSide,
  };
}
