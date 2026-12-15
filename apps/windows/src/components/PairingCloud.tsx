import { useEffect, useMemo, useRef } from "react";

import { VISUAL_FRAME_RATE, VISUAL_SIDE } from "../lib/visualCode";

interface PairingCloudProps {
  frames: Uint8Array[];
  mode: "waiting" | "confirming";
}

interface Particle {
  x: number;
  y: number;
  z: number;
  phase: number;
  wobble: number;
  speed: number;
  size: number;
  tint: number;
}

function mulberry(seed: number) {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function makeParticles(count: number): Particle[] {
  const next = mulberry(0x9e3779b9);
  return Array.from({ length: count }, () => {
    const cosTheta = next() * 2 - 1;
    const sinTheta = Math.sqrt(Math.max(0, 1 - cosTheta * cosTheta));
    const theta = next() * Math.PI * 2;
    const radius = Math.cbrt(next()) * 0.94;
    return {
      x: radius * sinTheta * Math.cos(theta),
      y: radius * sinTheta * Math.sin(theta),
      z: cosTheta * radius,
      phase: next() * Math.PI * 2,
      wobble: next() * Math.PI * 2,
      speed: 0.55 + next() * 0.75,
      size: 0.35 + next() * 0.45,
      tint: next(),
    };
  });
}

const SIZE = 320;

export function PairingCloud({ frames, mode }: PairingCloudProps) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const particles = useMemo(() => makeParticles(6000), []);

  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    const ratio = Math.min(window.devicePixelRatio || 1, 2);
    element.width = SIZE * ratio;
    element.height = SIZE * ratio;
    const context = element.getContext("2d");
    if (!context) return;
    let raf = 0;
    const pace = mode === "confirming" ? 1.25 : 1;

    const draw = (now: number) => {
      const time = now / 1000;
      const clock = time * pace;
      const center = SIZE / 2;
      const half = SIZE / 2;
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      context.clearRect(0, 0, SIZE, SIZE);

      const glow = context.createRadialGradient(center, center, 0, center, center, half * 0.94);
      glow.addColorStop(0, "rgba(95, 227, 206, 0.15)");
      glow.addColorStop(0.55, "rgba(115, 140, 255, 0.06)");
      glow.addColorStop(1, "rgba(0, 0, 0, 0)");
      context.fillStyle = glow;
      context.beginPath();
      context.arc(center, center, half * 0.94, 0, Math.PI * 2);
      context.fill();

      const frame = frames[Math.floor(time * VISUAL_FRAME_RATE) % frames.length];
      for (const particle of particles) {
        const angle =
          particle.phase +
          clock * particle.speed * (0.2 + 0.12 * particle.z) +
          0.45 * Math.sin(clock * 0.6 + particle.wobble + particle.z * 2);
        const radius = 1 + 0.04 * Math.sin(clock * 0.8 + particle.wobble);
        const x = (particle.x * Math.cos(angle) - particle.y * Math.sin(angle)) * radius;
        const y = (particle.x * Math.sin(angle) + particle.y * Math.cos(angle)) * radius;
        const depth = (particle.z + 1) / 2;
        const px = center + x * half;
        const py = center + y * half;

        let warm: boolean;
        if (frame && Math.abs(x) <= 0.54 && Math.abs(y) <= 0.54) {
          const column = Math.min(Math.max(Math.floor(((x + 0.54) / 1.08) * VISUAL_SIDE), 0), 14);
          const row = Math.min(Math.max(Math.floor(((y + 0.54) / 1.08) * VISUAL_SIDE), 0), 14);
          warm = frame[row * VISUAL_SIDE + column] === 1;
        } else {
          warm = particle.tint < 0.47;
        }
        const dot = particle.size * (0.75 + 0.5 * depth);
        const alpha = 0.58 + 0.36 * depth;
        context.beginPath();
        context.arc(px, py, dot, 0, Math.PI * 2);
        context.fillStyle = warm
          ? `rgba(255, 249, 240, ${alpha.toFixed(3)})`
          : `rgba(184, 209, 255, ${alpha.toFixed(3)})`;
        context.fill();
      }
    };

    const loop = (now: number) => {
      draw(now);
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(raf);
  }, [frames, mode, particles]);

  return <canvas aria-label="Pairing cloud" className="pairing-cloud" ref={canvas} />;
}
