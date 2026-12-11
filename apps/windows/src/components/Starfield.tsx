import { useEffect, useRef } from "react";

interface Star {
  x: number;
  y: number;
  radius: number;
  alpha: number;
}

const STAR_COUNT = 36;

export function Starfield() {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const context = canvas.getContext("2d");
    if (!context) return;

    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)");
    const stars: Star[] = Array.from({ length: STAR_COUNT }, () => ({
      x: Math.random(),
      y: Math.random(),
      radius: 0.35 + Math.random() * 0.6,
      alpha: 0.06 + Math.random() * 0.16,
    }));

    let width = 0;
    let height = 0;
    let frame = 0;
    let previous = 0;

    const resize = () => {
      const ratio = Math.min(window.devicePixelRatio || 1, 2);
      width = canvas.clientWidth;
      height = canvas.clientHeight;
      canvas.width = Math.max(1, Math.floor(width * ratio));
      canvas.height = Math.max(1, Math.floor(height * ratio));
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      draw();
    };

    const draw = () => {
      context.clearRect(0, 0, width, height);
      for (const star of stars) {
        context.beginPath();
        context.arc(
          star.x * width,
          star.y * height,
          star.radius,
          0,
          Math.PI * 2,
        );
        context.fillStyle = `rgba(233, 238, 241, ${Math.min(star.alpha, 0.22)})`;
        context.fill();
      }
    };

    const animate = (time: number) => {
      frame = requestAnimationFrame(animate);
      if (reduce.matches) return;
      if (time - previous < 50) return;
      const delta = Math.min(100, time - previous) / 1000;
      previous = time;
      for (const star of stars) {
        star.x += 0.2 * delta / Math.max(1, width);
        if (star.x > 1) star.x -= 1;
      }
      draw();
    };

    const observer = new ResizeObserver(resize);
    observer.observe(canvas);
    resize();
    frame = requestAnimationFrame(animate);

    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, []);

  return <canvas aria-hidden="true" className="starfield" ref={canvasRef} />;
}
