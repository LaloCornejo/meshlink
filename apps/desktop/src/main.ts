import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import QRCode from "qrcode";

type Peer = { device_id: string; name: string; paired_at: number };
type Status = {
  name: string;
  device_id: string;
  accessibility: boolean;
  displays: number;
  peers: Peer[];
};

const byId = <T extends HTMLElement>(id: string): T => {
  const element = document.getElementById(id);
  if (!element) throw new Error(`missing #${id}`);
  return element as T;
};

const deviceName = byId<HTMLElement>("device-name");
const deviceID = byId<HTMLElement>("device-id");
const displays = byId<HTMLElement>("displays");
const access = byId<HTMLElement>("access");
const conn = byId<HTMLElement>("conn");
const peersList = byId<HTMLUListElement>("peers");
const empty = byId<HTMLElement>("empty");
const logElement = byId<HTMLPreElement>("log");

const pairButton = byId<HTMLButtonElement>("pair");
const settingsButton = byId<HTMLButtonElement>("settings");
const modal = byId<HTMLDivElement>("modal");
const closeButton = byId<HTMLButtonElement>("close");
const cancelButton = byId<HTMLButtonElement>("cancel");
const confirmButton = byId<HTMLButtonElement>("confirm");
const qrCanvas = byId<HTMLCanvasElement>("qr");
const linkText = byId<HTMLElement>("link");
const sasWrap = byId<HTMLElement>("sas-wrap");
const sasDigits = byId<HTMLElement>("sas");
const pairError = byId<HTMLElement>("pair-error");

const lines: string[] = [];

function log(line: string): void {
  const stamp = new Date().toLocaleTimeString([], { hour12: false });
  lines.push(`${stamp}  ${line}`);
  if (lines.length > 200) lines.shift();
  logElement.textContent = lines.join("\n");
  logElement.scrollTop = logElement.scrollHeight;
}

function renderPeers(peers: Peer[]): void {
  peersList.replaceChildren();
  empty.classList.toggle("hidden", peers.length > 0);
  for (const peer of peers) {
    const item = document.createElement("li");
    const info = document.createElement("div");
    const name = document.createElement("strong");
    name.textContent = peer.name;
    const id = document.createElement("code");
    id.textContent = peer.device_id;
    info.append(name, id);

    const button = document.createElement("button");
    button.className = "ghost small";
    button.textContent = "Unpair";
    button.addEventListener("click", async () => {
      try {
        await invoke("unpair", { deviceId: peer.device_id });
        await refresh();
      } catch (error) {
        log(String(error));
      }
    });

    item.append(info, button);
    peersList.append(item);
  }
}

async function refresh(): Promise<void> {
  try {
    const status = await invoke<Status>("status");
    deviceName.textContent = status.name;
    deviceID.textContent = status.device_id || "creating…";
    displays.textContent = String(status.displays);
    access.textContent = status.accessibility ? "granted" : "needs permission";
    access.style.color = status.accessibility ? "var(--good)" : "var(--warn)";
    conn.textContent = status.device_id ? "target ready" : "starting";
    conn.className = `pill ${status.device_id ? "good" : "warn"}`;
    renderPeers(status.peers);
  } catch (error) {
    log(`status: ${String(error)}`);
  }
}

function openModal(): void {
  pairError.textContent = "";
  linkText.textContent = "";
  sasWrap.classList.add("hidden");
  sasDigits.textContent = "------";
  confirmButton.disabled = true;
  const context = qrCanvas.getContext("2d");
  context?.clearRect(0, 0, qrCanvas.width, qrCanvas.height);
  modal.classList.remove("hidden");
}

function closeModal(): void {
  modal.classList.add("hidden");
  void invoke("cancel_pairing").catch(() => {});
}

async function boot(): Promise<void> {
  window.addEventListener("error", (event) => log(`error: ${event.message}`));
  window.addEventListener("unhandledrejection", (event) => log(`rejected: ${String(event.reason)}`));

  pairButton.addEventListener("click", async () => {
    openModal();
    try {
      await invoke("start_pairing");
    } catch (error) {
      pairError.textContent = String(error);
    }
  });

  confirmButton.addEventListener("click", async () => {
    confirmButton.disabled = true;
    try {
      await invoke("confirm_pairing");
    } catch (error) {
      pairError.textContent = String(error);
      confirmButton.disabled = false;
    }
  });

  closeButton.addEventListener("click", closeModal);
  cancelButton.addEventListener("click", closeModal);
  settingsButton.addEventListener("click", () => {
    void invoke("open_accessibility");
  });

  log("boot");
  await refresh();
  log("status loaded");

  const register = async <T>(name: string, handler: (event: { payload: T }) => void) => {
    try {
      await listen<T>(name, handler);
    } catch (error) {
      log(`listen ${name}: ${String(error)}`);
    }
  };

  await register<string>("pairing-link", async (event) => {
    const link = event.payload;
    linkText.textContent = link;
    try {
      await QRCode.toCanvas(qrCanvas, link, {
        width: 248,
        margin: 1,
        color: { dark: "#0b0e14", light: "#ffffff" },
      });
    } catch (error) {
      log(`qr: ${String(error)}`);
    }
  });

  await register<string>("pairing-sas", (event) => {
    sasDigits.textContent = event.payload;
    sasWrap.classList.remove("hidden");
    confirmButton.disabled = false;
  });

  await register<string>("paired", (event) => {
    log(event.payload);
    void refresh();
    setTimeout(closeModal, 1500);
  });

  await register<string>("pairing-error", (event) => {
    pairError.textContent = event.payload;
    log(event.payload);
  });

  await register<string>("target-log", (event) => {
    log(event.payload);
    if (event.payload.includes("authenticated") || event.payload.includes("session")) {
      void refresh();
    }
  });

  await register<string>("target-error", (event) => {
    log(event.payload);
  });

  setInterval(() => void refresh(), 5000);
  log("desktop shell ready");
}

void boot();

// Background particle field.
const canvas = document.querySelector<HTMLCanvasElement>("#cloud");
if (canvas) {
  const context = canvas.getContext("2d");
  const points: { x: number; y: number; z: number; vx: number; vy: number; vz: number }[] = [];
  const count = 620;
  let width = 0;
  let height = 0;
  let dpr = 1;

  const resize = (): void => {
    dpr = Math.min(window.devicePixelRatio || 1, 2);
    width = window.innerWidth;
    height = window.innerHeight;
    canvas.width = Math.floor(width * dpr);
    canvas.height = Math.floor(height * dpr);
  };

  for (let index = 0; index < count; index += 1) {
    const theta = Math.random() * Math.PI * 2;
    const phi = Math.acos(2 * Math.random() - 1);
    const radius = 140 + Math.random() * 90;
    points.push({
      x: Math.sin(phi) * Math.cos(theta) * radius,
      y: Math.sin(phi) * Math.sin(theta) * radius * 0.62,
      z: Math.cos(phi) * radius,
      vx: (Math.random() - 0.5) * 0.16,
      vy: (Math.random() - 0.5) * 0.16,
      vz: (Math.random() - 0.5) * 0.16,
    });
  }

  let started = 0;
  const frame = (time: number): void => {
    if (!started) started = time;
    const elapsed = (time - started) / 1000;
    if (!context) return;
    context.setTransform(dpr, 0, 0, dpr, 0, 0);
    context.clearRect(0, 0, width, height);
    const centerX = width / 2;
    const centerY = height * 0.42;
    const turn = elapsed * 0.14;

    for (const point of points) {
      point.x += point.vx;
      point.y += point.vy;
      point.z += point.vz;
      if (Math.hypot(point.x, point.y, point.z) > 210) {
        point.vx *= -1;
        point.vy *= -1;
        point.vz *= -1;
      }
      const cos = Math.cos(turn);
      const sin = Math.sin(turn);
      const rx = point.x * cos - point.z * sin;
      const rz = point.x * sin + point.z * cos;
      const perspective = 460 / (460 + rz);
      const screenX = centerX + rx * perspective;
      const screenY = centerY + point.y * perspective;
      const alpha = Math.max(0.04, Math.min(0.38, perspective * 0.28));
      const size = Math.max(0.6, perspective * 1.3);
      context.fillStyle = `rgba(122, 215, 255, ${alpha})`;
      context.fillRect(screenX, screenY, size, size);
    }
    requestAnimationFrame(frame);
  };

  resize();
  window.addEventListener("resize", resize);
  requestAnimationFrame(frame);
}
