import { X } from "lucide-react";

export function ScreenStage({
  frame,
  onClose,
}: {
  frame: string | null;
  onClose: () => void;
}) {
  return (
    <section className="screen-stage">
      <div className="screen-stage__bar">
        <div className="screen-stage__title">
          <span className="micro">Remote screen</span>
          <span className="screen-stage__hint">MJPEG · 15 fps</span>
        </div>
        <button
          className="secondary-button screen-stage__close"
          onClick={onClose}
          type="button"
        >
          <X aria-hidden="true" size={12} strokeWidth={1.8} />
          Close
        </button>
      </div>
      <div className="screen-stage__body">
        {frame ? (
          <img alt="Remote screen" src={`data:image/jpeg;base64,${frame}`} />
        ) : (
          <p className="screen-stage__wait">
            Start edge control and move the pointer onto the Mac to see the screen.
          </p>
        )}
      </div>
    </section>
  );
}
