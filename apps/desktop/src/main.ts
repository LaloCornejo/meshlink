import { invoke } from "@tauri-apps/api/core";

type Point = { x: number; y: number; z: number; vx: number; vy: number; vz: number };

const canvas = document.querySelector<HTMLCanvasElement>("#cloud");
const status = document.querySelector<HTMLElement>("#status");
const version = document.querySelector<HTMLElement>("#version");

if (canvas && status) {
  const context = canvas.getContext("2d");
  const points: Point[] = [];
  const count = 900;
  let width = 0;
  let height = 0;
  let dpr = 1;

  const resize = () => {
    dpr = Math.min(window.devicePixelRatio || 1, 2);
    width = window.innerWidth;
    height = window.innerHeight;
    canvas.width = Math.floor(width * dpr);
    canvas.height = Math.floor(height * dpr);
  };

  const seed = () => {
    points.length = 0;
    for (let index = 0; index < count; index += 1) {
      const theta = Math.random() * Math.PI * 2;
      const phi = Math.acos(2 * Math.random() - 1);
      const radius = 120 + Math.random() * 60;
      points.push({
        x: Math.sin(phi) * Math.cos(theta) * radius,
        y: Math.sin(phi) * Math.sin(theta) * radius * 0.62,
        z: Math.cos(phi) * radius,
        vx: (Math.random() - 0.5) * 0.18,
        vy: (Math.random() - 0.5) * 0.18,
        vz: (Math.random() - 0.5) * 0.18,
      });
    }
  };

  let started = 0;
  const frame = (time: number) => {
    if (!started) started = time;
    const elapsed = (time - started) / 1000;
    if (!context) return;
    context.setTransform(dpr, 0, 0, dpr, 0, 0);
    context.clearRect(0, 0, width, height);
    const centerX = width / 2;
    const centerY = height * 0.46;
    const turn = elapsed * 0.18;

    for (const point of points) {
      point.x += point.vx;
      point.y += point.vy;
      point.z += point.vz;
      const distance = Math.hypot(point.x, point.y, point.z);
      if (distance > 190) {
        point.vx *= -1;
        point.vy *= -1;
        point.vz *= -1;
      }
      const cos = Math.cos(turn);
      const sin = Math.sin(turn);
      const rx = point.x * cos - point.z * sin;
      const rz = point.x * sin + point.z * cos;
      const perspective = 420 / (420 + rz);
      const screenX = centerX + rx * perspective;
      const screenY = centerY + point.y * perspective;
      const alpha = Math.max(0.08, Math.min(0.75, perspective * 0.55));
      const size = Math.max(0.6, perspective * 1.5);
      context.fillStyle = `rgba(122, 215, 255, ${alpha})`;
      context.fillRect(screenX, screenY, size, size);
    }
    requestAnimationFrame(frame);
  };

  resize();
  seed();
  window.addEventListener("resize", resize);
  requestAnimationFrame(frame);

  invoke<string>("version")
    .then((value) => {
      if (version) version.textContent = value;
      status.textContent = "transport shell ready";
    })
    .catch(() => {
      status.textContent = "browser preview";
    });
}
