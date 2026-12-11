import type { Platform } from "../types";

export function platformLabel(platform: Platform): string {
  switch (platform) {
    case "mac":
      return "Mac";
    case "iphone":
      return "iPhone";
    case "ipad":
      return "iPad";
    case "windows":
      return "Windows";
    default:
      return "Device";
  }
}

export function groupId(id: string): string {
  if (!id) return "—";
  return id.replace(/(.{4})/g, "$1 ").trim();
}

export function shortId(id: string): string {
  return id.slice(0, 8);
}

export function formatSas(sas: string): string {
  if (sas.length !== 6) return sas;
  return `${sas.slice(0, 3)} ${sas.slice(3)}`;
}

export function scaleLabel(scale: number): string {
  const percent = Math.round(scale * 100);
  return `${percent}%`;
}
